#include "rules.hpp"
#include <windows.h>
#include <bcrypt.h>
#include <array>
#include <vector>

namespace sfoar {
bool valid_database(const fs::path& dir) {
    const auto file = dir / L"versionlib-1-16-244-0.bin";
    std::vector<BYTE> buffer(5099968);
    HANDLE h = CreateFileW(file.c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr,
                           OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (h == INVALID_HANDLE_VALUE) return false;
    LARGE_INTEGER length{};
    DWORD n = 0;
    bool read = GetFileSizeEx(h, &length) && length.QuadPart == 5099968 &&
        ReadFile(h, buffer.data(), 5099968, &n, nullptr) && n == 5099968;
    CloseHandle(h);
    if (!read) return false;
    std::array<BYTE,32> digest{};
    constexpr std::array<BYTE,32> expected = {
        0x29,0x9e,0xa1,0xb4,0xda,0x35,0xb4,0x2e,0x9b,0xf1,0xb8,0xed,0x94,0xfa,0x98,0x06,
        0x94,0xa4,0xdc,0xbe,0xbf,0xc7,0x69,0x32,0x01,0x61,0x9c,0x4c,0x08,0xfa,0x49,0xd8};
    BCRYPT_ALG_HANDLE provider = nullptr;
    BCRYPT_HASH_HANDLE hash = nullptr;
    if (BCryptOpenAlgorithmProvider(&provider,BCRYPT_SHA256_ALGORITHM,nullptr,0)!=0) return false;
    const bool ok=BCryptCreateHash(provider,&hash,nullptr,0,nullptr,0,0)==0 &&
        BCryptHashData(hash,buffer.data(),5099968,0)==0 && BCryptFinishHash(hash,digest.data(),32,0)==0;
    if (hash) BCryptDestroyHash(hash);
    BCryptCloseAlgorithmProvider(provider,0);
    return ok && digest == expected;
}
}
