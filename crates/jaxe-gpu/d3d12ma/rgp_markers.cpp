// Minimal bindings to AMD's public D3D12 marker extension. Interface IDs and
// slot order: RGP 2.7.1 samples/AmdDxExt/{AmdExtD3D,AmdExtD3DDeviceApi}.h.
// Uses the same driver entry point as AMD's AmdPix3.h, without loading PIX,
// changing device creation, or requiring an Agility SDK/preview driver.
#include <d3d12.h>
#include <wrl/client.h>

struct __declspec(uuid("014937EC-9288-446F-A9AC-D75A8E3A984F")) OrbitAmdFactory : IUnknown {
    virtual HRESULT STDMETHODCALLTYPE CreateInterface(IUnknown*, REFIID, void**) = 0;
};

struct __declspec(uuid("4BBCAF68-EAF7-4FA4-B653-CB458C334A4E")) OrbitAmdDevice1 : IUnknown {
    // Inherited IAmdExtD3DDevice slot; never called here.
    virtual HRESULT STDMETHODCALLTYPE CreateGraphicsPipelineState(
        const void*, const D3D12_GRAPHICS_PIPELINE_STATE_DESC*, REFIID, void**) = 0;
    virtual void STDMETHODCALLTYPE PushMarker(ID3D12GraphicsCommandList*, const char*) = 0;
    virtual void STDMETHODCALLTYPE PopMarker(ID3D12GraphicsCommandList*) = 0;
    virtual void STDMETHODCALLTYPE SetMarker(ID3D12GraphicsCommandList*, const char*) = 0;
};

namespace {
using Microsoft::WRL::ComPtr;
struct MarkerDevice {
    ComPtr<ID3D12Device> device;
    ComPtr<OrbitAmdDevice1> extension;
    HMODULE module = nullptr;
    ~MarkerDevice() {
        extension.Reset();
        device.Reset();
        if (module) FreeLibrary(module);
    }

    OrbitAmdDevice1* get(ID3D12GraphicsCommandList* list) {
        ComPtr<ID3D12Device> current;
        if (FAILED(list->GetDevice(IID_PPV_ARGS(&current)))) return nullptr;
        if (device.Get() == current.Get()) return extension.Get();
        extension.Reset();
        device = current;
        // Resolve only the already-loaded AMD driver. Never search/load a DLL
        // from the application directory. Retain it until COM objects release.
        if (!module && !GetModuleHandleExW(0, L"amdxc64.dll", &module)) return nullptr;
        using Create = HRESULT (__cdecl *)(IUnknown*, REFIID, void**);
        auto create = reinterpret_cast<Create>(GetProcAddress(module, "AmdExtD3DCreateInterface"));
        if (!create) return nullptr;
        ComPtr<OrbitAmdFactory> factory;
        if (FAILED(create(current.Get(), __uuidof(OrbitAmdFactory),
                          reinterpret_cast<void**>(factory.GetAddressOf()))) || !factory) return nullptr;
        if (FAILED(factory->CreateInterface(current.Get(), __uuidof(OrbitAmdDevice1),
                     reinterpret_cast<void**>(extension.GetAddressOf())))) extension.Reset();
        return extension.Get();
    }
};
thread_local MarkerDevice marker_device;
}

extern "C" int orbit_rgp_push(ID3D12GraphicsCommandList* list, const char* text) {
    if (!list || !text) return 0;
    auto extension = marker_device.get(list);
    if (!extension) return 0;
    extension->PushMarker(list, text);
    return 1;
}

extern "C" void orbit_rgp_pop(ID3D12GraphicsCommandList* list) {
    // Same thread/device as push; no lookup or initialization while closing.
    if (marker_device.extension) marker_device.extension->PopMarker(list);
}
