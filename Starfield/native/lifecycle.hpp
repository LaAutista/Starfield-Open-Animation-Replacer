#pragma once
#include <atomic>
#include <cstddef>
#include <cstring>
#include <PluginAPI.h.txt>

namespace sfoar {
constexpr std::uint32_t version = 0x00040000;  // 0.4.0
constexpr std::uint32_t runtime = 0x01100f40;  // 1.16.244.0
constexpr std::uint32_t extender = 0x00020150; // 0.2.21
using Bus = SFSEMessagingInterface;
enum class Bind { pending, ready, rejected };

class Session {
    std::atomic<bool> suspended{false};
    std::atomic<Bind> binding{Bind::pending};
    std::atomic_flag busy = ATOMIC_FLAG_INIT;
public:
    bool active() const noexcept {
        return binding.load() == Bind::ready && !suspended.load();
    }

    bool start(const SFSEInterface* api, bool (*preflight)(), Bus::EventCallback callback) const {
        if (!api || api->interfaceVersion != SFSEInterface::kInterfaceVersion ||
            api->sfseVersion != extender || api->runtimeVersion != runtime ||
            !api->QueryInterface || !api->GetPluginHandle || !preflight()) return false;
        const auto handle = api->GetPluginHandle();
        if (handle == static_cast<PluginHandle>(kPluginHandle_Invalid)) return false;
        auto* bus = static_cast<Bus*>(api->QueryInterface(kInterface_Messaging));
        return bus && bus->interfaceVersion == Bus::kInterfaceVersion &&
               bus->RegisterListener && bus->RegisterListener(handle, "SFSE", callback);
    }

    void receive(const Bus::Message* msg, Bind (*bind)() noexcept) noexcept {
        if (!msg || !msg->sender || std::strcmp(msg->sender, "SFSE") != 0) return;
        switch (msg->type) {
        case Bus::kMessage_PreLoadGame: suspended.store(true); break;
        case Bus::kMessage_PostLoadGame: suspended.store(false); break;
        case Bus::kMessage_PostDataLoad:
        case Bus::kMessage_PostPostDataLoad:
            if (!busy.test_and_set()) {
                if (binding.load() == Bind::pending) binding.store(bind());
                busy.clear();
            }
            break;
        }
    }
};
}
