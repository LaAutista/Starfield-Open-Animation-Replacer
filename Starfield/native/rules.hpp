#pragma once
#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <map>
#include <string>
#include <string_view>

namespace sfoar {
using U = std::uint32_t;
using I = std::int32_t;
namespace fs = std::filesystem;
struct Snapshot { U actor, base, race, group, view, weapon, flags, level, magazine; };
struct Rule {
    U group, view, keyword;
    I priority;
    U disabled, count, instructions[256];
};
static_assert(sizeof(Snapshot)==36 && sizeof(Rule)==1048 && alignof(Rule)==4);
using Resolver = U(*)(const void*, const std::uint8_t*, U, U) noexcept;
using FormCheck = U(*)(U, U) noexcept;
extern "C" U sfoar_compile(const std::uint8_t*, U, const void*, Resolver, Rule*, U*) noexcept;
extern "C" U sfoar_choose(const Rule*, U, const Snapshot*) noexcept;
extern "C" U sfoar_validate(const Rule*, FormCheck) noexcept;
struct NameOrder {
    using is_transparent = void;
    bool operator()(std::string_view a, std::string_view b) const noexcept;
};
class Files {
    struct Index { U prefix, mask; };
    std::map<std::string, Index, NameOrder> entries;
public:
    bool add(std::string_view name, U flags, U full, U medium, U small_slot);
    U resolve(std::string_view name, U id) const noexcept;
};
void log(std::string_view text) noexcept;
I reload(const fs::path& root, const Files& files, FormCheck check) noexcept;
I count() noexcept;
I choose(const Snapshot&) noexcept;
bool valid_database(const fs::path& dir);
bool enabled() noexcept;
fs::path plugin_directory();
}
