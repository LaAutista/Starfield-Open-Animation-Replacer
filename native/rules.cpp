#include "rules.hpp"
#include <windows.h>
#include <shlobj.h>
#include <algorithm>
#include <atomic>
#include <bit>
#include <cstdio>
#include <memory>
#include <stdexcept>
#include <utility>
#include <vector>

namespace sfoar {
namespace {
constexpr U limit = 512;
SRWLOCK lock = SRWLOCK_INIT;
std::atomic_flag loading = ATOMIC_FLAG_INIT;
std::vector<Rule> table;
struct Finish { ~Finish() { loading.clear(); } };
struct Reader {
    Reader() { AcquireSRWLockShared(&lock); }
    ~Reader() { ReleaseSRWLockShared(&lock); }
};
struct Handle {
    HANDLE h;
    ~Handle() { if(h != INVALID_HANDLE_VALUE) CloseHandle(h); }
};

char fold(char c) noexcept { return (c >= 'A' && c <= 'Z') ? static_cast<char>(c + 32) : c; }

U resolve(const void* context, const std::uint8_t* data, U len, U local) noexcept {
    if (!context || !data || !len || len > 259) return 0;
    return static_cast<const Files*>(context)->resolve(
        std::string_view(reinterpret_cast<const char*>(data), len), local);
}

using Paths = std::map<std::string, fs::path, NameOrder>;
void discover(const fs::path& root, unsigned depth, unsigned& scanned, Paths& paths) {
    for (const auto& entry : fs::directory_iterator(root)) {
        if (++scanned > 4096) throw std::runtime_error("too many entries under SFOAR");
        const auto& path = entry.path();
        const auto attr = GetFileAttributesW(path.c_str());
        if (attr == INVALID_FILE_ATTRIBUTES || (attr & FILE_ATTRIBUTE_REPARSE_POINT))
            throw std::runtime_error("inaccessible entry or filesystem link under SFOAR");
        const auto& leaf = path.filename().wstring();
        if (attr & FILE_ATTRIBUTE_DIRECTORY) {
            if (depth < 2) discover(path, depth+1, scanned, paths);
            continue;
        }
        if (_wcsicmp(leaf.c_str(),L"config.json") != 0) continue;
        if (depth != 2) throw std::runtime_error("expected Pack/Submod/config.json");
        auto parent = path.parent_path();
        auto key = (parent.parent_path().filename() / parent.filename()).generic_u8string();
        if (paths.size() == limit || !paths.emplace(std::string(key.begin(),key.end()), path).second)
            throw std::runtime_error("too many rules or duplicate submod name");
    }
}
std::vector<std::uint8_t> read_file(const fs::path& path) {
    Handle h{CreateFileW(path.c_str(),GENERIC_READ,FILE_SHARE_READ,nullptr,OPEN_EXISTING,
                         FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_SEQUENTIAL_SCAN,nullptr)};
    BY_HANDLE_FILE_INFORMATION info{};
    if (h.h==INVALID_HANDLE_VALUE || !GetFileInformationByHandle(h.h,&info) ||
        (info.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY)) ||
        info.nFileSizeHigh || info.nFileSizeLow==0 || info.nFileSizeLow>65536)
        throw std::runtime_error("invalid config size, type or file access");
    std::vector<std::uint8_t> bytes(info.nFileSizeLow);
    DWORD read=0;
    if (!ReadFile(h.h,bytes.data(),info.nFileSizeLow,&read,nullptr) || read!=info.nFileSizeLow)
        throw std::runtime_error("incomplete config read");
    return bytes;
}
}

bool NameOrder::operator()(std::string_view a, std::string_view b) const noexcept {
    return std::lexicographical_compare(a.begin(),a.end(),b.begin(),b.end(),
        [](char x,char y){return static_cast<unsigned char>(fold(x))<static_cast<unsigned char>(fold(y));});
}
bool Files::add(std::string_view name, U flags, U full, U medium, U small_slot) {
    constexpr U light=0x100, update=0x200, mid=0x400;
    if (flags & update) return true; // Update files introduce no independent FormID space.
    if (name.empty() || name.size()>259 || (flags & (light|mid))==(light|mid)) return false;
    Index value{};
    if (flags & light) {
        if (small_slot > 0xfff) return false;
        value = {0xfe000000 | (small_slot<<12), 0xfff};
    } else if (flags & mid) {
        if (medium>255) return false;
        value = {0xfd000000 | (medium<<16), 0xffff};
    } else {
        if (full>=0xfd) return false;
        value = {full<<24, 0xffffff};
    }
    auto [it,added] = entries.emplace(name,value);
    return added || (it->second.prefix==value.prefix && it->second.mask==value.mask);
}
U Files::resolve(std::string_view name, U local) const noexcept {
    const auto it=entries.find(name);
    if (it==entries.end() || local==0 || local>it->second.mask) return 0;
    return it->second.prefix | local;
}

void log(std::string_view message) noexcept {
    try {
        std::string line = "[SFOAR] ";
        line.append(message.substr(0,2048));
        line.append("\r\n");
        OutputDebugStringA(line.c_str());
        wchar_t docs[MAX_PATH]{};
        if (SHGetFolderPathW(nullptr,CSIDL_PERSONAL,nullptr,SHGFP_TYPE_CURRENT,docs)!=S_OK) return;
        auto dir=fs::path(docs)/L"My Games"/L"Starfield"/L"SFSE"/L"Logs";
        fs::create_directories(dir);
        Handle file{CreateFileW((dir/L"SFOAR.log").c_str(),FILE_APPEND_DATA,FILE_SHARE_READ | FILE_SHARE_WRITE,
            nullptr,OPEN_ALWAYS,FILE_ATTRIBUTE_NORMAL|FILE_FLAG_OPEN_REPARSE_POINT,nullptr)};
        DWORD n=0;
        if(file.h!=INVALID_HANDLE_VALUE) WriteFile(file.h,line.data(),static_cast<DWORD>(line.size()),&n,nullptr);
    } catch (...) {}
}

I reload(const fs::path& root, const Files& files, FormCheck check) noexcept {
    if (loading.test_and_set()) return -1;
    Finish finish;
    try {
        Paths paths;
        unsigned scanned=0;
        DWORD attr=GetFileAttributesW(root.c_str());
        if (attr==INVALID_FILE_ATTRIBUTES || !(attr&FILE_ATTRIBUTE_DIRECTORY) ||
            (attr&FILE_ATTRIBUTE_REPARSE_POINT)) throw std::runtime_error("SFOAR config root unavailable or linked");
        discover(root,0,scanned,paths);
        std::vector<Rule> next;
        next.reserve(paths.size());
        for (const auto& [key,path] : paths) {
            auto bytes=read_file(path);
            Rule rule{};
            U offset=0;
            U error=sfoar_compile(bytes.data(),static_cast<U>(bytes.size()),&files,resolve,&rule,&offset);
            if (error) {
                log(key+" config error "+std::to_string(error)+" at byte "+std::to_string(offset));
                return -1;
            }
            if (sfoar_validate(&rule,check)!=1) {
                log(key+" has a missing or wrongly typed game form");
                return -1;
            }
            next.push_back(rule);
        }
        I result=static_cast<I>(next.size());
        auto text="Loaded "+std::to_string(result)+" config(s)";
        AcquireSRWLockExclusive(&lock);
        table.swap(next);
        ReleaseSRWLockExclusive(&lock);
        log(text);
        return result;
    } catch (const std::exception& e) {
        log(e.what());
    } catch (...) {
        log("Unexpected config load failure");
    }
    return -1;
}
I count() noexcept {
    Reader hold;
    return static_cast<I>(table.size());
}
I choose(const Snapshot& state) noexcept {
    Reader hold;
    return std::bit_cast<I>(sfoar_choose(table.data(),static_cast<U>(table.size()),&state));
}
}
