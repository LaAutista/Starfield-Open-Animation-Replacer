#include <RE/Starfield.h>
#include <cstdio>
#include <RE/B/BSScriptUtil.h>
#include <SFSE/Version.h>
#include "lifecycle.hpp"

#include "rules.hpp"
namespace sfoar {
static_assert(version == REL::Version(0, 4, 0, 0).pack());
static_assert(runtime == SFSE::RUNTIME_SF_1_16_244.pack());
static_assert(extender == SFSE::SFSE_PACK_LATEST.pack());
// These numeric identities are also checked in the pinned v22 database before linking.
namespace nf = RE::ID::BSScript::Internal::NF_util::NativeFunctionBase;
static_assert(RE::ID::GameVM::Singleton.id() == 937585);
static_assert(RE::ID::BSStringPool::GetEntry.id() == 1186742);
static_assert(RE::ID::BSStringPool::Entry::Release.id() == 139340);
static_assert(RE::ID::BSScript::Stack::GetPageForFrame.id() == 138020);
static_assert(RE::ID::BSScript::StackFrame::GetVariable.id() == 84986);
static_assert(nf::Call.id() == 138074 && nf::GetParam.id() == 138061);
static_assert(nf::GetSourceFilename.id() == 138065 && nf::GetParamInfo.id() == 138067);
static_assert(nf::Unk_15.id() == 138068);
static_assert(RE::ID::MemoryManager::GetSingleton.id() == 35721);
static_assert(RE::ID::MemoryManager::Allocate.id() == 123792 && RE::ID::MemoryManager::Free.id() == 123793);

static_assert(RE::ID::TESDataHandler::Singleton.id() == 937572);
static_assert(RE::ID::TESForm::LookupByID.id()==47401);
static_assert(offsetof(RE::TESDataHandler,compiledFileCollection)==0x1580);
static_assert(offsetof(RE::TESFile,fileName)==0x38);
static_assert(offsetof(RE::TESForm,formID)==0x28 && offsetof(RE::TESForm,formType)==0x2e);

static bool load_files(const RE::BSTArray<RE::TESFile*>& array, Files& files) {
    if (array.size()>4608 || array.size()>array.capacity() || (!array.empty() && !array.data())) return false;
    for (U i=0;i<array.size();++i) {
        auto* file = array[i];
        if (!file) continue;
        const auto size=strnlen(file->fileName,sizeof(file->fileName));
        const auto index=file->fileIndex;
        if (!files.add({file->fileName,size},file->fileFlags.underlying(),
                       index.fullIndex,index.mediumIndex,index.smallIndex)) return false;
    }
    return true;
}
static U check_form(U id,U role) noexcept {
    using F=RE::FormType;
    constexpr F types[]={F::kNONE,F::kFLST,F::kKYWD,F::kACHR,F::kNPC_,F::kRACE,F::kWEAP};
    if (role==0 || role>=std::size(types)) return 0;
    const auto* form=RE::TESForm::LookupByID(id);
    return form && form->GetFormID()==id && form->GetFormType()==types[role] ? 1u : 0u;
}
static I read_rules() noexcept {
    try {
        const auto* handler=RE::TESDataHandler::GetSingleton();
        if (!handler) return -1;
        const auto& compiled=handler->compiledFileCollection;
        Files files;
        if (!load_files(compiled.files,files) || !load_files(compiled.smallFiles,files) ||
            !load_files(compiled.mediumFiles,files) || files.resolve("Starfield.esm",0x14)!=0x14) {
            log("Compiled file map unavailable");
            return -1;
        }
        return reload(plugin_directory()/L"SFOAR",files,check_form);
    } catch (...) {
        log("Could not read compiled game files");
        return -1;
    }
}
// The load messages precede first 3D. A referenced persistent form may
// not yet resolve at startup. Give it exactly one later typed lookup pass
// at a live event. A manual reload always takes precedence.
static std::atomic<bool> retry_startup{false};
static std::atomic<unsigned> samples_left{16};
static void sample(const Snapshot& state, I result) noexcept {
    unsigned left = samples_left.load(std::memory_order_relaxed);
    while (left && !samples_left.compare_exchange_weak(left, left - 1, std::memory_order_relaxed)) {}
    if (!left) return;
    char line[160];
    const int n = std::snprintf(line,sizeof(line),
        "Selection actor=%08X group=%08X view=%u flags=%02X keyword=%08X",
        state.actor,state.group,state.view,state.flags,static_cast<U>(result));
    if (n>0 && static_cast<std::size_t>(n)<sizeof(line)) log(line);
}

static I select_route(std::monostate, I actor, I base, I race, I group, I view,
                      I weapon, I flags, I level, I magazine) {
    if (!enabled()) return 0;
    if (retry_startup.exchange(false)) {
        log("Retrying startup rules on first actor request");
        if (read_rules() < 0) log("Automatic retry failed. Correct the pack and reload.");
    }
    const Snapshot state{U(actor),U(base),U(race),U(group),U(view),U(weapon),U(flags),U(level),U(magazine)};
    const I selected = choose(state);
    sample(state,selected);
    return selected;
}
static I reload_rules(std::monostate) {
    if (!enabled()) return -1;
    retry_startup.store(false);
    I n=read_rules();
    if (n<0) log("Reload refused, retaining the previous rules");
    return n;
}
static I rule_count(std::monostate) {
    return enabled() ? count() : -1;
}
Bind bind_vm() noexcept {
    try {
        auto* game=RE::GameVM::GetSingleton();
        auto* vm=game ? game->GetVM() : nullptr;
        if (!vm || !RE::TESDataHandler::GetSingleton()) return Bind::pending;
        const auto bind=[vm](const char* name,auto callback) {
            auto* fn=new RE::BSScript::NativeFunction("SFOAR_API",name,callback,false);
            if (!vm->BindNativeMethod(fn)) return false;
            vm->SetCallableFromTasklets("SFOAR_API",name,false);
            return true;
        };
        if (!bind("SelectRoute",&select_route) || !bind("Reload",&reload_rules) ||
            !bind("RuleCount",&rule_count)) {
            log("Native registration failed");
            return Bind::rejected;
        }
        if (read_rules()<0) {
            retry_startup.store(true);
            log("Startup without rules. One actor-event retry pending.");
        }
        return Bind::ready;
    } catch (...) {
        log("Native registration interrupted");
        return Bind::rejected;
    }
}
}
