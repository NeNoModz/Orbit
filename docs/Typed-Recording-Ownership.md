# Typed ownership before heavier asynchronous recording

Base: scalar-state worker 32abd6f. Experimental, unmerged. Native FPS unmeasured.

The prior Deferred.kept vector erased every retained D3D12 object to IUnknown.
The Windows Rust type cannot transfer that erased handle safely. This change
retains explicit Resource, PipelineState, RootSignature and DescriptorHeap types
through a sealed trait and enum. No generic unknown object or blanket unsafe
Send implementation is accepted. Every current caller must type-check against
that closed set. Compiler checks require the retained enum to be Send.

The original retained-id set, insertion order, deferred mutex and release point
are unchanged. Each first retention clones its typed COM reference instead of
QueryInterface(IUnknown). No per-object Box or new GPU operation is introduced.
The enum may increase per-entry storage; no performance improvement is claimed.
The RT scratch retention also holds its original typed resource.

WARP tests create real D3D12 software-device resources, drop the caller handle,
transfer the retained typed owner across a thread and inspect its metadata;
another test uses the actual Deferred dedup helper. A separate compile probe
checks HostList Send. Passing that probe establishes a Rust type property only,
not permission to move active recordings or delay descriptor reads.

Heavy binding still resolves live title pointers, pipeline readiness, descriptor
records, dynamic slots and memory mappings. Those observations stay on the caller
until a separately validated snapshot protocol exists. Existing idle/retired
unsafe transfer wrappers are not reused as proof for active list recording.
