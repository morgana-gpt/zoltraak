// SPDX-License-Identifier: MIT OR Apache-2.0
#include <metal_stdlib>
using namespace metal;

// Split each 32-position mask into five six-bit digits and one two-bit
// tail. Compute 64 subset sums per digit (unused tail positions are zero).
// The same position weights apply to all blocks, packs and coefficients.
kernel void prepare_weights(device const uint4 *weights [[buffer(0)]],
                            device uint4 *table [[buffer(1)]],
                            uint i [[thread_position_in_grid]]) {
    uint4 sum = 0;
    for (uint bit = 0; bit < 6; ++bit) {
        uint position = ((i / 64) % 6) * 6 + bit;
        if (position < 32)
            sum ^= weights[(i / 384) * 32 + position] & (0u - ((i >> bit) & 1u));
    }
    table[i] = sum;
}

// Carry-less multiplication of two degree <= 23 binary polynomials.
inline uint2 product(uint a, uint b) {
    // Each eight-bit digit times a 24-bit input fits in one uint.
    // Combine the three shifted partial products at the end.
    uint low = 0, high = 0;
    #pragma unroll
    for (uint i = 0; i < 8; ++i) low ^= (a << i) & (0u - ((b >> i) & 1u));
    #pragma unroll
    for (uint i = 0; i < 8; ++i) high ^= (a << i) & (0u - ((b >> (i + 8)) & 1u));
    uint top = 0;
    #pragma unroll
    for (uint i = 0; i < 8; ++i) top ^= (a << i) & (0u - ((b >> (i + 16)) & 1u));
    return uint2(low ^ (high << 8) ^ (top << 16), (high >> 24) ^ (top >> 16));
}

// Exchange a bit of the lane index with the same bit of the coefficient
// index. Five exchanges transpose two 32 x 32 bit matrices in registers.
inline uint2 exchange(uint2 v, uint lane, ushort step, uint mask) {
    uint2 other = simd_shuffle_xor(v, step);
    return (lane & step) ? ((v & ~mask) | ((other >> step) & mask))
                         : ((v & mask) | ((other & mask) << step));
}

// One SIMD group per (block, pack). Each lane gathers one z position,
// transposes to one coefficient and applies its weights immediately. No
// intermediate 48-word plane matrix crosses the dispatch boundary.
kernel void chi_positions(device const ushort *input [[buffer(0)]],
                          device const uint4 *lut [[buffer(1)]],
                          device uint4 *sums [[buffer(2)]],
                          device const uint4 *table [[buffer(3)]],
                          uint i [[thread_position_in_grid]],
                          uint lane [[thread_index_in_simdgroup]]) {
    const uint slot = i / 32;
    const uint q = slot % 32;
    const uint base = (slot / 32) * 1600 * 32;
    uint4 lo = 0, hi = 0;
    for (uint y = 0; y < 10; ++y) {
        const uint start = (y / 2) * 10 + (y % 2);
        uint4 e[5];
        #pragma unroll
        for (uint x = 0; x < 5; ++x) {
            uint raw = input[base + ((start + 2 * x) * 32 + lane) * 32 + q];
            e[x] = lut[raw & 255] ^ lut[256 + (raw >> 8)];
        }
        #pragma unroll
        for (uint x = 0; x < 5; ++x) {
            uint4 c = e[(x + 2) % 5];
            uint2 v = product(e[(x + 1) % 5].x, c.x) ^ e[x].yz ^ c.yz;
            v = exchange(v, lane, 1, 0x55555555u);
            v = exchange(v, lane, 2, 0x33333333u);
            v = exchange(v, lane, 4, 0x0f0f0f0fu);
            v = exchange(v, lane, 8, 0x00ff00ffu);
            v = exchange(v, lane, 16, 0x0000ffffu);
            device const uint4 *w = table + (start + 2 * x) * 384;
            #pragma unroll
            for (uint j = 0; j < 6; ++j) {
                lo ^= w[j * 64 + ((v.x >> (6 * j)) & 63)];
                if (lane < 15) hi ^= w[j * 64 + ((v.y >> (6 * j)) & 63)];
            }
        }
    }
    sums[slot * 47 + lane] = lo;
    if (lane < 15) sums[slot * 47 + lane + 32] = hi;
}

// leanVM F128 = K[y]/(y^2 + x*y + 1), K = GF(2)[x]/(x^64 + x^4 + x^3 + x + 1).
// a.xy and a.zw are the two little-endian K limbs. Each high carry
// reduces by 0x1b, while the carry between words only shifts by one bit.
inline uint4 times_x(uint4 a) {
    uint4 top = a >> 31;
    return (a << 1) ^ (top.yxwz * uint4(27, 1, 27, 1));
}

// Apply four Horner steps together. For each K limb the low word
// receives the high nibble times x^4 + x^3 + x + 1, and the high
// word receives the four bits shifted out of the low word.
inline uint4 field_product(uint4 a, uint4 b) {
    uint4 ay = uint4(a.zw, a.xy ^ times_x(a).zw);
    uint4 a0 = a, y0 = ay;
    uint4 a1 = times_x(a0), y1 = times_x(y0);
    uint4 a2 = times_x(a1), y2 = times_x(y1);
    uint4 a3 = times_x(a2), y3 = times_x(y2);
    uint4 sum = 0;
    for (uint j = 0; j < 2; ++j) {
        uint2 bits = (j == 0) ? b.yw : b.xz;
        #pragma unroll 8
        for (uint k = 0; k < 8; ++k) {
            uint4 top = sum.yxwz >> 28;
            uint4 carry = top ^ ((top << 1) ^ (top << 3) ^ (top << 4)) * uint4(1, 0, 1, 0);
            sum = (sum << 4) ^ carry;
            sum ^= (a0 & (0u - ((bits.x >> 28) & 1u))) ^ (y0 & (0u - ((bits.y >> 28) & 1u)));
            sum ^= (a1 & (0u - ((bits.x >> 29) & 1u))) ^ (y1 & (0u - ((bits.y >> 29) & 1u)));
            sum ^= (a2 & (0u - ((bits.x >> 30) & 1u))) ^ (y2 & (0u - ((bits.y >> 30) & 1u)));
            sum ^= (a3 & (0u - ((bits.x >> 31) & 1u))) ^ (y3 & (0u - ((bits.y >> 31) & 1u)));
            bits <<= 4;
        }
    }
    return sum;
}

kernel void sum_blocks(device const uint4 *sums [[buffer(0)]],
                       device const uint4 *eq [[buffer(1)]],
                       device uint4 *out [[buffer(2)]],
                       constant uint &blocks [[buffer(3)]],
                       uint i [[thread_position_in_grid]],
                       uint lane [[thread_index_in_simdgroup]]) {
    uint coefficient = i / 32;
    uint4 sum = 0;
    for (uint b = lane; b < blocks; b += 32)
        sum ^= field_product(sums[b * 1504 + coefficient], eq[b]);
    for (ushort d = 16; d; d >>= 1) sum ^= simd_shuffle_xor(sum, d);
    if (lane == 0) out[coefficient] = sum;
}
