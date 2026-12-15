// Independent scalar oracle plus ASan/UBSan for the C++ implementation.
#include "descriptor_slots.h"
#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <limits>
#include <vector>
static constexpr uint32_t none = std::numeric_limits<uint32_t>::max();
static void require(bool value) { if (!value) { std::fputs("C++ oracle mismatch\n",stderr); std::abort(); } }
static uint32_t reference(const std::vector<uint8_t>& state, uint32_t cursor, uint32_t n) {
    if (n == 0 || n > state.size()) return none;
    for (uint32_t lo : {std::min(cursor,static_cast<uint32_t>(state.size())),0u}) {
        uint32_t run=0;
        for (uint32_t at=lo;at<state.size();++at) {
            run=state[at]?0:run+1;
            if (run==n) return at+1-n;
        }
    }
    return none;
}
int main() {
    uint32_t seed=0x7800abcdu;
    auto next=[&]() {seed^=seed<<13;seed^=seed>>17;seed^=seed<<5;return seed;};
    for (uint32_t len : {0u,1u,2u,63u,64u,65u,127u,128u,129u,1024u}) {
        std::vector<uint64_t> words((len+63)/64,0);
        std::vector<uint8_t> state(len,0);
        std::vector<uint32_t> out(len);
        for (unsigned i=0;i<20000;++i) {
            uint32_t cursor=next()%(len+2),n=next()%(len+2);
            require(orbit_cpp_slots_find(words.data(),words.size(),len,cursor,n)==reference(state,cursor,n));
            uint32_t first=next()%(len+2);
            if (next()%2==0) {
                const bool valid=first<=len && n<=len-first;
                require(orbit_cpp_slots_take(words.data(),words.size(),len,first,n)==static_cast<uint32_t>(valid));
                if (valid) std::fill(state.begin()+first,state.begin()+first+n,uint8_t{1});
            } else {
                const uint32_t end=static_cast<uint32_t>(std::min(static_cast<uint64_t>(first)+n,static_cast<uint64_t>(len)));
                std::vector<uint32_t> expected;
                for (uint32_t at=first;at<end;++at) {if(state[at])expected.push_back(at);state[at]=0;}
                const uint32_t got=orbit_cpp_slots_release(words.data(),words.size(),len,first,n,out.data(),out.size());
                require(got==expected.size() && std::equal(expected.begin(),expected.end(),out.begin()));
            }
        }
    }
    uint64_t full=~uint64_t(0);
    require(orbit_cpp_slots_find(nullptr,1,64,0,1)==none);
    require(orbit_cpp_slots_find(&full,0,64,0,1)==none);
    require(orbit_cpp_slots_take(&full,1,64,63,none)==0);
    require(orbit_cpp_slots_release(&full,1,64,0,64,nullptr,0)==none);
    require(full==~uint64_t(0));
    require(orbit_cpp_slots_release(&full,1,64,none,none,nullptr,0)==0);
    std::puts("PASS C++ scalar oracle and invalid requests (200000 seeded operations)");
}
