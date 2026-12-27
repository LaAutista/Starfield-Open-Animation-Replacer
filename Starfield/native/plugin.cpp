#include "lifecycle.hpp"
#include "rules.hpp"
#include <windows.h>
#include <filesystem>
#include <vector>

extern "C" IMAGE_DOS_HEADER __ImageBase;
namespace sfoar {
Session session;
Bind bind_vm() noexcept;
bool enabled() noexcept { return session.active(); }

static std::filesystem::path module(HMODULE image) {
    wchar_t buf[MAX_PATH]{};
    auto n = GetModuleFileNameW(image, buf, MAX_PATH);
    if (!n || n >= MAX_PATH) return {};
    return buf;
}

fs::path plugin_directory() { return module(reinterpret_cast<HMODULE>(&__ImageBase)).parent_path(); }

// Preflight before even the first REL lookup. The pinned SDK can terminate on a
// missing address library. Require its exact path convention and verified file.
static bool preflight() {
    const auto host = module(nullptr);
    if (_wcsicmp(host.filename().c_str(), L"Starfield.exe")) return false;
    DWORD size = GetFileVersionInfoSizeW(host.c_str(), nullptr);
    if (!size || size > 1048576) return false;
    std::vector<BYTE> data(size);
    VS_FIXEDFILEINFO* info = nullptr;
    UINT bytes = 0;
    if (!GetFileVersionInfoW(host.c_str(), 0, size, data.data()) ||
        !VerQueryValueW(data.data(), L"\\", reinterpret_cast<void**>(&info), &bytes) ||
        bytes < sizeof(*info) || !info || info->dwSignature != VS_FFI_SIGNATURE ||
        info->dwFileVersionMS != MAKELONG(16, 1) || info->dwFileVersionLS != MAKELONG(0, 244))
        return false;
    const auto dir = plugin_directory();
    if (_wcsicmp(dir.filename().c_str(), L"Plugins") ||
        _wcsicmp(dir.parent_path().filename().c_str(), L"SFSE")) return false;
    return valid_database(dir);
}

static void receive(Bus::Message* msg) noexcept {
    session.receive(msg, bind_vm);
    if (msg && msg->sender && std::strcmp(msg->sender, "SFSE") == 0 &&
        (msg->type == Bus::kMessage_PostDataLoad || msg->type == Bus::kMessage_PostPostDataLoad)) {
        log(session.active() ? "Native API ready" : "Native API inactive");
    }
}
}
using Meta = SFSEPluginVersionData;
extern "C" {
__declspec(dllexport) constinit Meta SFSEPlugin_Version = {
    Meta::kVersion, sfoar::version, "SFOAR", "Private Starfield OAR",
    Meta::kAddressIndependence_AddressLibraryV2, Meta::kStructureIndependence_1_14_70_Layout,
    {sfoar::runtime}, sfoar::extender, 0, 0
};
__declspec(dllexport) bool SFSEPlugin_Load(const SFSEInterface* api) noexcept {
    try {
        bool started=sfoar::session.start(api, sfoar::preflight, sfoar::receive);
        if (started) sfoar::log("0.4.0 accepted Starfield 1.16.244.0 and SFSE 0.2.21");
        else OutputDebugStringA("[SFOAR] Unsupported host, extender or Address Library\n");
        return started;
    } catch (...) {
        return false;
    }
}
}
