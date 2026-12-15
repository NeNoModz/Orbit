// C++20 prototype of the existing Rust bitset algorithm. This file is
// linked only into the standalone experiment, never into jaxe-gpu.
#include "descriptor_slots.h"
#include <algorithm>
#include <bit>
#include <limits>

namespace {
constexpr uint32_t absent = std::numeric_limits<uint32_t>::max();
constexpr uint64_t all = std::numeric_limits<uint64_t>::max();
bool storage(const uint64_t* words, size_t word_count, uint32_t len) noexcept {
    const size_t needed = (static_cast<size_t>(len) + 63u) / 64u;
    return word_count >= needed && (needed == 0 || words != nullptr);
}
uint32_t in_range(const uint64_t* words, uint32_t at, uint32_t end, uint32_t count) noexcept {
    uint32_t run = 0;
    while (at < end) {
        const uint32_t shift = at % 64;
        const uint32_t width = std::min(64u - shift, end - at);
        const uint64_t bits = words[at / 64] >> shift;
        const uint32_t free = std::min(static_cast<uint32_t>(std::countr_zero(bits)), width);
        if (free != 0) {
            if (count - run <= free) return at - run;
            run += free;
            at += free;
        } else {
            at += std::min(static_cast<uint32_t>(std::countr_one(bits)), width);
            run = 0;
        }
    }
    return absent;
}
}

extern "C" uint32_t orbit_cpp_slots_find(const uint64_t* words, size_t word_count,
    uint32_t len, uint32_t cursor, uint32_t count) noexcept {
    if (!storage(words, word_count, len) || count == 0 || count > len) return absent;
    cursor = std::min(cursor, len);
    const uint32_t found = in_range(words, cursor, len, count);
    if (found != absent || cursor == 0) return found;
    return in_range(words, 0, len, count);
}

extern "C" uint32_t orbit_cpp_slots_take(uint64_t* words, size_t word_count,
    uint32_t len, uint32_t first, uint32_t count) noexcept {
    if (!storage(words, word_count, len) || first > len || count > len - first) return 0;
    const uint32_t end = first + count;
    for (uint32_t at = first; at < end;) {
        const uint32_t shift = at % 64;
        const uint32_t width = std::min(64u - shift, end - at);
        words[at / 64] |= (all >> (64u - width)) << shift;
        at += width;
    }
    return 1;
}

extern "C" uint32_t orbit_cpp_slots_release(uint64_t* words, size_t word_count,
    uint32_t len, uint32_t first, uint32_t count, uint32_t* indices, size_t capacity) noexcept {
    if (!storage(words, word_count, len)) return absent;
    const uint32_t start = std::min(first, len);
    const uint32_t end = static_cast<uint32_t>(std::min(
        static_cast<uint64_t>(first) + count, static_cast<uint64_t>(len)));
    const uint32_t span = end - start;
    if (capacity < span || (span != 0 && indices == nullptr)) return absent;
    uint32_t written = 0;
    for (uint32_t at = start; at < end;) {
        const uint32_t shift = at % 64;
        const uint32_t width = std::min(64u - shift, end - at);
        const uint64_t mask = (all >> (64u - width)) << shift;
        uint64_t released = words[at / 64] & mask;
        words[at / 64] &= ~mask;
        const uint32_t base = (at / 64) * 64;
        while (released != 0) {
            indices[written++] = base + static_cast<uint32_t>(std::countr_zero(released));
            released &= released - 1;
        }
        at += width;
    }
    return written;
}
