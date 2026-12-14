// Execute the actual DXIL on D3D12 WARP and compare complete output images.
// Build with the Windows SDK from Test-Clarity.ps1. No game or vendor SDK.
#define NOMINMAX
#include <windows.h>
#include <d3d12.h>
#include <d3d12sdklayers.h>
#include <dxgi1_4.h>
#include <wrl/client.h>
#include <DirectXMath.h>
#include <DirectXPackedVector.h>
#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fstream>
#include <iterator>
#include <stdexcept>
#include <string>
#include <vector>
using Microsoft::WRL::ComPtr;
using Pixel = std::array<float, 4>;

struct Format { DXGI_FORMAT kind; UINT bytes; const char* name; float maximum; };
static const std::array<Format,5> formats{{
    {DXGI_FORMAT_R32G32B32A32_FLOAT,16,"RGBA32F",65504.f},
    {DXGI_FORMAT_R16G16B16A16_FLOAT,8,"RGBA16F",65504.f},
    {DXGI_FORMAT_R11G11B10_FLOAT,4,"R11G11B10F",64512.f},
    {DXGI_FORMAT_R10G10B10A2_UNORM,4,"RGB10A2",1.f},
    {DXGI_FORMAT_R8G8B8A8_UNORM,4,"RGBA8",1.f},
}};
static void encode(const Pixel& p, const Format& f, uint8_t* out) {
    using namespace DirectX::PackedVector;
    if(f.kind==DXGI_FORMAT_R32G32B32A32_FLOAT) {std::memcpy(out,p.data(),16);return;}
    if(f.kind==DXGI_FORMAT_R16G16B16A16_FLOAT) {
        std::array<HALF,4> h{};
        for(int c=0;c<4;++c) h[c]=XMConvertFloatToHalf(p[c]);
        std::memcpy(out,h.data(),8); return;
    }
    if(f.kind==DXGI_FORMAT_R11G11B10_FLOAT) {
        XMFLOAT3PK packed(p[0],p[1],p[2]);
        std::memcpy(out,&packed.v,4); return;
    }
    uint32_t packed=0;
    for(int c=0;c<4;++c) {
        UINT bits=f.kind==DXGI_FORMAT_R8G8B8A8_UNORM?8u:(c==3?2u:10u);
        UINT shift=f.kind==DXGI_FORMAT_R8G8B8A8_UNORM?8u*c:10u*c;
        UINT top=(1u<<bits)-1u;
        packed|=static_cast<UINT>(std::nearbyint(std::clamp(p[c],0.f,1.f)*float(top)))<<shift;
    }
    std::memcpy(out,&packed,4);
}
static Pixel decode(const uint8_t* in, const Format& f) {
    using namespace DirectX::PackedVector;
    Pixel p{};
    if(f.kind==DXGI_FORMAT_R32G32B32A32_FLOAT) {std::memcpy(p.data(),in,16);return p;}
    if(f.kind==DXGI_FORMAT_R16G16B16A16_FLOAT) {
        std::array<HALF,4> h{};std::memcpy(h.data(),in,8);
        for(int c=0;c<4;++c) p[c]=XMConvertHalfToFloat(h[c]);
        return p;
    }
    uint32_t packed=0;std::memcpy(&packed,in,4);
    if(f.kind==DXGI_FORMAT_R11G11B10_FLOAT) {
        XMFLOAT3PK v(packed);DirectX::XMFLOAT4 loaded;
        DirectX::XMStoreFloat4(&loaded,XMLoadFloat3PK(&v));
        return {loaded.x,loaded.y,loaded.z,1.f};
    }
    for(int c=0;c<4;++c) {
        UINT bits=f.kind==DXGI_FORMAT_R8G8B8A8_UNORM?8u:(c==3?2u:10u);
        UINT shift=f.kind==DXGI_FORMAT_R8G8B8A8_UNORM?8u*c:10u*c;
        UINT top=(1u<<bits)-1u;p[c]=float((packed>>shift)&top)/float(top);
    }
    return p;
}
static Pixel quantize(const Pixel& p,const Format& f) {std::array<uint8_t,16> b{};encode(p,f,b.data());return decode(b.data(),f);}
struct Result { std::vector<Pixel> pixels; std::vector<uint8_t> encoded; };

static void require(bool ok, const char* message) {
    if (!ok) throw std::runtime_error(message);
}
static void check(HRESULT hr, const char* operation) {
    if (FAILED(hr)) {
        char message[256];
        std::snprintf(message, sizeof(message), "%s failed (0x%08lx)", operation, static_cast<unsigned long>(hr));
        throw std::runtime_error(message);
    }
}
static std::vector<char> bytes(const char* path) {
    std::ifstream file(path, std::ios::binary);
    require(file.good(), "DXIL file unavailable");
    return std::vector<char>(std::istreambuf_iterator<char>(file), {});
}
static float luma(const Pixel& p) { return p[0]*0.2126f + p[1]*0.7152f + p[2]*0.0722f; }
static float smooth(float lo, float hi, float v) {
    float t = std::clamp((v-lo)/(hi-lo), 0.f, 1.f);
    return t*t*(3.f-2.f*t);
}
static Pixel reference(const Pixel& rgb, const std::array<float, 4>& n, float amount, bool hdr, bool directional, float maximum) {
    float y = luma(rgb), lo = *std::min_element(n.begin(), n.end()), hi = *std::max_element(n.begin(), n.end());
    float floor = hdr ? .004f : .035f;
    float denominator = std::abs(hi)+std::abs(lo)+floor;
    float contrast = (hi-lo)/denominator;
    float weight = smooth(.018f,.085f,contrast)*(1.f-.75f*smooth(.48f,.95f,contrast));
    float base = y-(n[0]+n[1]+n[2]+n[3])*.25f, detail = base;
    if (directional) {
        float gx = std::abs(n[0]-n[1]), gy = std::abs(n[2]-n[3]);
        float h = .5f+.35f*(gx-gy)/(gx+gy+floor);
        float edge = y-((n[2]+n[3])*.5f*(1.f-h)+(n[0]+n[1])*.5f*h);
        float allowance=.7f*std::abs(base);
        detail=std::clamp(edge,base-allowance,base+allowance);
    }
    float room = std::max(0.f, detail > 0.f ? hi-y : y-lo);
    float bound = std::min(room*.45f, std::max(y,0.f)*(hdr?.16f:.09f));
    float delta = std::clamp(detail*(hdr?1.35f:1.f), -bound, bound);
    float gain = 1.f+amount*weight*delta/std::max(y,floor);
    if (!hdr) gain = std::min(gain, 1.f/std::max({rgb[0],rgb[1],rgb[2],.001f}));
    else gain = std::min(gain,std::max(1.f,maximum/std::max({std::abs(rgb[0]),std::abs(rgb[1]),std::abs(rgb[2]),.001f})));
    return {rgb[0]*gain, rgb[1]*gain, rgb[2]*gain, rgb[3]};
}

struct Gpu {
    ComPtr<ID3D12Device> device;
    ComPtr<ID3D12CommandQueue> queue;
    ComPtr<ID3D12RootSignature> root;
    ComPtr<ID3D12InfoQueue> info;
    ComPtr<ID3D12Fence> fence;
    HANDLE event = nullptr;
    UINT64 serial = 0;
    std::array<ComPtr<ID3D12PipelineState>, 3> pipelines;

    Gpu(char** paths) {
        ComPtr<ID3D12Debug> debug;
        if (SUCCEEDED(D3D12GetDebugInterface(IID_PPV_ARGS(&debug)))) debug->EnableDebugLayer();
        ComPtr<IDXGIFactory4> factory;
        check(CreateDXGIFactory2(0,IID_PPV_ARGS(&factory)), "DXGI factory");
        ComPtr<IDXGIAdapter> adapter;
        check(factory->EnumWarpAdapter(IID_PPV_ARGS(&adapter)), "WARP adapter");
        check(D3D12CreateDevice(adapter.Get(),D3D_FEATURE_LEVEL_12_0,IID_PPV_ARGS(&device)), "WARP device");
        device.As(&info);
        D3D12_COMMAND_QUEUE_DESC q{};
        q.Type = D3D12_COMMAND_LIST_TYPE_DIRECT;
        check(device->CreateCommandQueue(&q,IID_PPV_ARGS(&queue)), "queue");
        check(device->CreateFence(0,D3D12_FENCE_FLAG_NONE,IID_PPV_ARGS(&fence)), "fence");
        D3D12_DESCRIPTOR_RANGE ranges[2]{};
        ranges[0] = {D3D12_DESCRIPTOR_RANGE_TYPE_SRV,1,0,0,0};
        ranges[1] = {D3D12_DESCRIPTOR_RANGE_TYPE_UAV,1,0,0,1};
        D3D12_ROOT_PARAMETER params[2]{};
        params[0].ParameterType = D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;
        params[0].Constants = {0,0,8};
        params[1].ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;
        params[1].DescriptorTable = {2,ranges};
        D3D12_ROOT_SIGNATURE_DESC desc{};
        desc.NumParameters = 2;
        desc.pParameters = params;
        ComPtr<ID3DBlob> blob, errors;
        check(D3D12SerializeRootSignature(&desc,D3D_ROOT_SIGNATURE_VERSION_1,&blob,&errors), "root serialization");
        check(device->CreateRootSignature(0,blob->GetBufferPointer(),blob->GetBufferSize(),IID_PPV_ARGS(&root)), "root signature");
        for (int i=0;i<3;++i) {
            auto code = bytes(paths[i]);
            D3D12_COMPUTE_PIPELINE_STATE_DESC pso{};
            pso.pRootSignature = root.Get();
            pso.CS = {code.data(),code.size()};
            check(device->CreateComputePipelineState(&pso,IID_PPV_ARGS(&pipelines[i])), "compute pipeline");
        }
        event = CreateEventW(nullptr,FALSE,FALSE,nullptr);
        require(event != nullptr, "event creation failed");
    }
    ~Gpu() { if (event) CloseHandle(event); }
    ComPtr<ID3D12Resource> resource(const D3D12_RESOURCE_DESC& desc, D3D12_HEAP_TYPE type, D3D12_RESOURCE_STATES state) {
        D3D12_HEAP_PROPERTIES heap{};
        heap.Type = type;
        ComPtr<ID3D12Resource> result;
        check(device->CreateCommittedResource(&heap,D3D12_HEAP_FLAG_NONE,&desc,state,nullptr,IID_PPV_ARGS(&result)), "resource");
        return result;
    }
    ComPtr<ID3D12Resource> buffer(UINT64 size, D3D12_HEAP_TYPE type, D3D12_RESOURCE_STATES state) {
        D3D12_RESOURCE_DESC desc{};
        desc.Dimension=D3D12_RESOURCE_DIMENSION_BUFFER;
        desc.Width=size; desc.Height=1; desc.DepthOrArraySize=1; desc.MipLevels=1;
        desc.SampleDesc.Count=1; desc.Layout=D3D12_TEXTURE_LAYOUT_ROW_MAJOR;
        return resource(desc,type,state);
    }
    void validate() {
        if (!info) return;
        for (UINT64 i=0;i<info->GetNumStoredMessagesAllowedByRetrievalFilter();++i) {
            SIZE_T size=0;
            check(info->GetMessage(i,nullptr,&size), "debug message size");
            std::vector<char> data(size);
            auto* message=reinterpret_cast<D3D12_MESSAGE*>(data.data());
            check(info->GetMessage(i,message,&size), "debug message");
            if (message->Severity<=D3D12_MESSAGE_SEVERITY_ERROR) throw std::runtime_error(message->pDescription);
        }
        info->ClearStoredMessages();
    }
    Result run(UINT w, UINT h, const std::vector<Pixel>& pixels, int variant, bool hdr, float amount, const Format& format) {
        D3D12_RESOURCE_DESC desc{};
        desc.Dimension=D3D12_RESOURCE_DIMENSION_TEXTURE2D;
        desc.Width=w; desc.Height=h; desc.DepthOrArraySize=1; desc.MipLevels=1;
        desc.Format=format.kind;
        desc.SampleDesc.Count=1;
        auto input=resource(desc,D3D12_HEAP_TYPE_DEFAULT,D3D12_RESOURCE_STATE_COPY_DEST);
        desc.Flags=D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        auto output=resource(desc,D3D12_HEAP_TYPE_DEFAULT,D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
        D3D12_PLACED_SUBRESOURCE_FOOTPRINT footprint{};
        UINT64 size=0;
        device->GetCopyableFootprints(&desc,0,1,0,&footprint,nullptr,nullptr,&size);
        auto upload=buffer(size,D3D12_HEAP_TYPE_UPLOAD,D3D12_RESOURCE_STATE_GENERIC_READ);
        auto readback=buffer(size,D3D12_HEAP_TYPE_READBACK,D3D12_RESOURCE_STATE_COPY_DEST);
        void* mapped=nullptr;
        D3D12_RANGE empty{0,0};
        check(upload->Map(0,&empty,&mapped), "upload map");
        for (UINT y=0;y<h;++y) for(UINT x=0;x<w;++x) encode(pixels[size_t(y)*w+x],format,static_cast<uint8_t*>(mapped)+footprint.Offset+y*footprint.Footprint.RowPitch+x*format.bytes);
        upload->Unmap(0,nullptr);
        D3D12_DESCRIPTOR_HEAP_DESC hd{};
        hd.Type=D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        hd.NumDescriptors=2; hd.Flags=D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE;
        ComPtr<ID3D12DescriptorHeap> views;
        check(device->CreateDescriptorHeap(&hd,IID_PPV_ARGS(&views)), "views");
        auto cpu=views->GetCPUDescriptorHandleForHeapStart();
        device->CreateShaderResourceView(input.Get(),nullptr,cpu);
        cpu.ptr+=device->GetDescriptorHandleIncrementSize(hd.Type);
        device->CreateUnorderedAccessView(output.Get(),nullptr,nullptr,cpu);
        ComPtr<ID3D12CommandAllocator> allocator;
        ComPtr<ID3D12GraphicsCommandList> list;
        check(device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT,IID_PPV_ARGS(&allocator)), "allocator");
        check(device->CreateCommandList(0,D3D12_COMMAND_LIST_TYPE_DIRECT,allocator.Get(),nullptr,IID_PPV_ARGS(&list)), "command list");
        D3D12_TEXTURE_COPY_LOCATION from{}, to{};
        from.pResource=upload.Get(); from.Type=D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT; from.PlacedFootprint=footprint;
        to.pResource=input.Get(); to.Type=D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;
        list->CopyTextureRegion(&to,0,0,0,&from,nullptr);
        auto transition=[&](ID3D12Resource* r,D3D12_RESOURCE_STATES before,D3D12_RESOURCE_STATES after) {
            D3D12_RESOURCE_BARRIER b{};
            b.Type=D3D12_RESOURCE_BARRIER_TYPE_TRANSITION;
            b.Transition={r,D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,before,after};
            list->ResourceBarrier(1,&b);
        };
        transition(input.Get(),D3D12_RESOURCE_STATE_COPY_DEST,D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
        ID3D12DescriptorHeap* heaps[]={views.Get()};
        list->SetDescriptorHeaps(1,heaps);
        list->SetComputeRootSignature(root.Get());
        list->SetPipelineState(pipelines[variant].Get());
        struct { UINT w,h; float amount; UINT hdr; float maximum; UINT pad[3]; } settings{w,h,amount,UINT(hdr),format.maximum,{0,0,0}};
        list->SetComputeRoot32BitConstants(0,8,&settings,0);
        list->SetComputeRootDescriptorTable(1,views->GetGPUDescriptorHandleForHeapStart());
        list->Dispatch((w+7)/8,(h+7)/8,1);
        transition(output.Get(),D3D12_RESOURCE_STATE_UNORDERED_ACCESS,D3D12_RESOURCE_STATE_COPY_SOURCE);
        from.pResource=output.Get(); from.Type=D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX; from.SubresourceIndex=0;
        to.pResource=readback.Get(); to.Type=D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT; to.PlacedFootprint=footprint;
        list->CopyTextureRegion(&to,0,0,0,&from,nullptr);
        check(list->Close(), "close");
        ID3D12CommandList* lists[]={list.Get()};
        queue->ExecuteCommandLists(1,lists);
        check(queue->Signal(fence.Get(),++serial), "signal");
        check(fence->SetEventOnCompletion(serial,event), "fence event");
        require(WaitForSingleObject(event,60000)==WAIT_OBJECT_0,"WARP dispatch timed out");
        check(device->GetDeviceRemovedReason(), "device status");
        D3D12_RANGE read{0,static_cast<SIZE_T>(size)};
        check(readback->Map(0,&read,&mapped), "readback map");
        Result result;
        result.pixels.resize(pixels.size());result.encoded.resize(pixels.size()*format.bytes);
        for (UINT y=0;y<h;++y) {
            auto row=result.encoded.data()+size_t(y)*w*format.bytes;
            std::memcpy(row,static_cast<char*>(mapped)+footprint.Offset+y*footprint.Footprint.RowPitch,size_t(w)*format.bytes);
            for(UINT x=0;x<w;++x) result.pixels[size_t(y)*w+x]=decode(row+x*format.bytes,format);
        }
        readback->Unmap(0,&empty);
        validate();
        return result;
    }
};

static void compare(float actual,float expected, float tolerance,const char* message) {
    require(std::isfinite(actual) && std::isfinite(expected), "non-finite shader output");
    if (std::abs(actual-expected)>tolerance*std::max(1.f,std::abs(expected))) {
        std::fprintf(stderr,"%s: actual %.9g expected %.9g\n",message,actual,expected);
        throw std::runtime_error(message);
    }
}

int main(int argc,char** argv) {
    try {
        require(argc==4,"usage: test-clarity natural.dxil directional-reference.dxil directional-shared.dxil");
        Gpu gpu(argv+1);
        UINT seed=0x7800;
        auto random=[&]() { seed^=seed<<13;seed^=seed>>17;seed^=seed<<5;return (seed&0xffffff)/float(0xffffff); };
        const std::array<std::array<UINT,2>,9> sizes{{{1,1},{1,9},{9,1},{7,7},{8,8},{9,9},{67,31},{65,33},{3840,2160}}};
        size_t checked=0;
        float maxDifference=0.f;
        for (const auto& format:formats) for (auto size:sizes) for (bool hdr:{false,true}) {
            UINT w=size[0],h=size[1];
            // Large images cover all group boundaries with one random scene.
            // Small cases additionally cover extrema, soft edges and flat areas.
            int patterns=w>1000?1:12;
            for (int pattern=0;pattern<patterns;++pattern) {
                std::vector<Pixel> input(size_t(w)*h);
                for (UINT y=0;y<h;++y) for (UINT x=0;x<w;++x) {
                    auto& p=input[size_t(y)*w+x];
                    for (int c=0;c<3;++c) {
                        if (pattern==0) p[c]=random()*(hdr?8.f:1.f);
                        if (pattern==1) p[c]=.45f;
                        if (pattern==2) p[c]=x<w/2?.32f:.63f;
                        if (pattern==3) p[c]=y<h/2?.32f:.63f;
                        if (pattern==4) p[c]=(x+y)%2?1.f:0.f;
                        if (pattern==5) p[c]=hdr?(random()-.25f)*.1f:random()*.003f;
                        if (pattern==6) {
                            p[c]=.45f;
                            if (x%3==1 && y%3==1) p[c]+=(x+y)%2?1e-7f:-1e-7f;
                            else if (y%3==1) p[c]=x%3==0?.1f:.9f;
                            else if (x%3==1) p[c]=y%3==0?.3f:.5f;
                        }
                    }
                    if(pattern==7) p={-.004f,-.004f,-.004f,1.f};
                    if(pattern==7 && (x+y)%2) p={0.f,0.f,0.f,1.f};
                    if(pattern==8) p=hdr?Pixel{-.02f,.015f,.002f,1.f}:Pixel{.001f,.002f,.003f,1.f};
                    if(pattern>=9) {
                        float high=hdr?format.maximum:1.f;
                        p={0.f,0.f,0.f,1.f};
                        if(x%3==0 && y%3==1) p={high,high,high,1.f};
                        if(x%3==1 && y%3==1) {
                            p={high,high*.3f,high*.2f,1.f};
                            if(hdr && format.kind==DXGI_FORMAT_R11G11B10_FLOAT) p[0]=65024.f;
                            if(hdr && pattern==11) p={-high,high,high*.5f,1.f};
                        }
                    }
                    p[3]=random();
                    p=quantize(p,format);
                }
                // Exercise every production strength, including bypass.
                float amount=pattern==10?0.f:(w>1000?.65f:std::array<float,4>{0.f,.35f,.65f,1.f}[(pattern+w+h)%4]);
                auto natural=gpu.run(w,h,input,0,hdr,amount,format);
                auto referenceGpu=gpu.run(w,h,input,1,hdr,amount,format);
                auto shared=gpu.run(w,h,input,2,hdr,amount,format);
                for (UINT y=0;y<h;++y) for (UINT x=0;x<w;++x) {
                    size_t i=size_t(y)*w+x;
                    auto at=[&](UINT px,UINT py) {return luma(input[size_t(py)*w+px]);};
                    std::array<float,4> n{at(x?x-1:0,y),at(std::min(x+1,w-1),y),at(x,y?y-1:0),at(x,std::min(y+1,h-1))};
                    auto expected=quantize(reference(input[i],n,amount,hdr,false,format.maximum),format);
                    auto edge=quantize(reference(input[i],n,amount,hdr,true,format.maximum),format);
                    for (int c=0;c<4;++c) {
                        float tolerance=format.kind==DXGI_FORMAT_R32G32B32A32_FLOAT?2e-5f:
                            format.kind==DXGI_FORMAT_R16G16B16A16_FLOAT?.0011f:
                            format.kind==DXGI_FORMAT_R11G11B10_FLOAT?.033f:
                            format.kind==DXGI_FORMAT_R10G10B10A2_UNORM?(c==3?1.f/3:1.f/1023):1.f/255;
                        compare(natural.pixels[i][c],expected[c],tolerance,"natural CPU/GPU mismatch");
                        compare(referenceGpu.pixels[i][c],edge[c],tolerance,"directional CPU/GPU mismatch");
                        compare(shared.pixels[i][c],referenceGpu.pixels[i][c],2e-6f,"shared/reference shader mismatch");
                        maxDifference=std::max(maxDifference,std::abs(shared.pixels[i][c]-referenceGpu.pixels[i][c]));
                    }
                    require(natural.pixels[i][3]==input[i][3] && referenceGpu.pixels[i][3]==input[i][3] && shared.pixels[i][3]==input[i][3],"alpha changed");
                    checked++;
                }
                require(shared.encoded==referenceGpu.encoded,"shared/reference encoded texture mismatch");
                if(amount==0.f) {
                    std::vector<uint8_t> before(input.size()*format.bytes);
                    for(size_t i=0;i<input.size();++i) encode(input[i],format,before.data()+i*format.bytes);
                    require(shared.encoded==before && natural.encoded==before,"zero strength changed stored input");
                }
                std::printf("PASS %s %ux%u %s pattern %d\n",format.name,w,h,hdr?"HDR":"SDR",pattern);
            }
        }
        std::printf("PASS %zu pixels, five texture formats, three compiled DXIL variants, max shared/reference difference %.9g\n",checked,maxDifference);
        std::puts("WARP correctness tests only. Hardware FPS and motion quality remain unmeasured.");
        return 0;
    } catch(const std::exception& e) {
        std::fprintf(stderr,"FAIL %s\n",e.what());
        return 1;
    }
}
