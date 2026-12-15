// Experimental C ABI for descriptor occupancy only. No D3D12 objects.
#pragma once
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
#define ORBIT_NOEXCEPT noexcept
extern "C" {
#else
#define ORBIT_NOEXCEPT
#endif
// Callers own valid, aligned arrays. Every function checks logical lengths.
// Find returns UINT32_MAX for no run or an invalid request.
uint32_t orbit_cpp_slots_find(const uint64_t* words, size_t word_count,
    uint32_t len, uint32_t cursor, uint32_t count) ORBIT_NOEXCEPT;
// Take returns 1 on success and 0 for invalid storage or request bounds.
uint32_t orbit_cpp_slots_take(uint64_t* words, size_t word_count,
    uint32_t len, uint32_t first, uint32_t count) ORBIT_NOEXCEPT;
// Returns the number of ascending indices written, or UINT32_MAX on invalid
// storage/capacity. Invalid requests do not mutate occupancy. Count/first
// are clipped to the physical heap like Rust's release_range.
uint32_t orbit_cpp_slots_release(uint64_t* words, size_t word_count,
    uint32_t len, uint32_t first, uint32_t count,
    uint32_t* indices, size_t capacity) ORBIT_NOEXCEPT;
#ifdef __cplusplus
}
#endif
#undef ORBIT_NOEXCEPT
