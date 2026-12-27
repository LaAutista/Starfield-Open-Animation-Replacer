#include "lifecycle.hpp"
#include <cassert>
#include <iostream>

using namespace sfoar;
static Session app;
static Bind outcome = Bind::pending;
static unsigned binds = 0;
static Bind bind_vm() noexcept { ++binds; return outcome; }
static void receive(Bus::Message* msg) { app.receive(msg, bind_vm); }
static bool allowed = false;
static bool preflight() { return allowed; }
static unsigned queries = 0;
static PluginHandle handle = 7;
static PluginHandle get_handle() { return handle; }
static bool accept = false;
static Bus::EventCallback listener = nullptr;
static bool subscribe(PluginHandle h, const char* sender, Bus::EventCallback cb) {
    assert(h == 7 && !std::strcmp(sender, "SFSE") && cb);
    if (accept) listener = cb;
    return accept;
}
static Bus bus{1, subscribe, nullptr};
static void* query(std::uint32_t kind) {
    ++queries;
    assert(kind == kInterface_Messaging);
    return &bus;
}
static void send(std::uint32_t kind, const char* sender = "SFSE") {
    Bus::Message msg{sender, kind, 0, nullptr};
    listener(&msg);
}
int main() {
    SFSEInterface api{extender, runtime, 1, query, get_handle, nullptr};
    auto start = [&]{return app.start(&api, preflight, receive);};
    assert(!app.active() && !app.start(nullptr, preflight, receive));
    assert(!start());
    allowed = true;
    for (auto field : {&api.sfseVersion, &api.runtimeVersion, &api.interfaceVersion}) {
        ++*field;
        assert(!start());
        --*field;
    }
    api.GetPluginHandle = nullptr;
    assert(!start());
    api.GetPluginHandle = get_handle;
    api.QueryInterface = nullptr;
    assert(!start());
    api.QueryInterface = query;
    handle = static_cast<PluginHandle>(kPluginHandle_Invalid);
    assert(!start() && !queries);
    handle = 7;
    bus.interfaceVersion = 0;
    assert(!start());
    bus.interfaceVersion = 1;
    bus.RegisterListener = nullptr;
    assert(!start());
    bus.RegisterListener = subscribe;
    assert(!start() && !listener);
    accept = true;
    assert(start() && listener);
    listener(nullptr);
    send(Bus::kMessage_PostDataLoad, nullptr);
    send(Bus::kMessage_PostDataLoad, "another");
    send(Bus::kMessage_PostLoad);
    send(Bus::kMessage_PostLoadGame);
    assert(!binds && !app.active());
    send(Bus::kMessage_PostDataLoad);
    assert(binds == 1 && !app.active());
    outcome = Bind::ready;
    send(Bus::kMessage_PostPostDataLoad);
    assert(binds == 2 && app.active());
    for (int i = 0; i < 100; ++i) {
        send(Bus::kMessage_PostDataLoad);
        send(Bus::kMessage_PreLoadGame);
        assert(!app.active());
        send(Bus::kMessage_PostLoadGame);
        assert(app.active() && binds == 2);
    }
    Session rejected;
    outcome = Bind::rejected;
    Bus::Message late{"SFSE", Bus::kMessage_PostPostDataLoad, 0, nullptr};
    rejected.receive(&late, bind_vm);
    outcome = Bind::ready;
    rejected.receive(&late, bind_vm);
    assert(!rejected.active() && binds == 3);
    std::cout << "PASS SFSE interface gates, listener, transient missing VM, permanent rejection, 100 load cycles\n";
}
