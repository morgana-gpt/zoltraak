// SPDX-License-Identifier: MIT OR Apache-2.0
// Bit-sliced Skip. One word holds the same bit of 32 consecutive positions,
// so a thread evaluates one (half, mixed point) at 32 positions together and
// needs only the product's 47 words, not 32 separate integers.

// Transpose the 32 x 32 bit matrix whose rows are the lanes' words.
inline uint flip(uint v, uint lane) {
    #pragma unroll
    for (uint i = 0; i < 5; ++i) {
        const ushort step = 16 >> i;
        const uint mask = 0xffffffffu / ((1u << step) + 1u);
        const uint other = simd_shuffle_xor(v, step);
        v = (lane & step) ? ((v & ~mask) | ((other >> step) & mask))
                          : ((v & mask) | ((other & mask) << step));
    }
    return v;
}

// The RMFE embedding of 16 instance bits into 24 coefficients. This is a
// fixed GF(2)-linear map, written with its common subexpressions shared.
inline __attribute__((always_inline)) void embed(thread const uint *v, thread uint *e) {
    const uint t16 = v[1] ^ v[13], t17 = v[8] ^ v[11], t18 = v[6] ^ v[9], t19 = v[4] ^ t16;
    const uint t20 = v[5] ^ v[10], t21 = v[7] ^ v[14], t22 = v[12] ^ t17, t23 = v[2] ^ v[3];
    const uint t24 = v[15] ^ t18, t25 = t18 ^ t22, t26 = v[0] ^ t23, t27 = t19 ^ t20;
    const uint t28 = v[2] ^ t24, t29 = v[3] ^ t21, t30 = v[1] ^ t22, t31 = v[4] ^ v[5];
    const uint t32 = v[12] ^ t20, t33 = t25 ^ t26, t34 = v[11] ^ t16, t35 = v[14] ^ t30;
    const uint t36 = v[12] ^ t26, t37 = v[15] ^ t27, t38 = t19 ^ t36, t39 = t21 ^ t28;
    const uint t40 = v[4] ^ v[13], t41 = v[10] ^ t19, t42 = t27 ^ t29, t43 = t17 ^ t37;
    const uint t44 = v[8] ^ t21, t45 = v[7] ^ t25, t46 = v[2] ^ t44, t47 = v[3] ^ v[6];
    const uint t48 = v[0] ^ t31, t49 = v[1] ^ t32, t50 = v[0] ^ v[12], t51 = v[5] ^ t30;
    const uint t52 = t20 ^ t33, t53 = t38 ^ t44, t54 = t39 ^ t40, t55 = v[2] ^ t43;
    const uint t56 = t20 ^ t24, t57 = t29 ^ t56, t58 = v[1] ^ t48, t59 = t35 ^ t47;
    const uint t60 = v[3] ^ t34, t61 = v[14] ^ t19, t62 = t40 ^ t52, t63 = t41 ^ t45;
    const uint t64 = t28 ^ t51, t65 = v[9] ^ t42, t66 = v[9] ^ t43, t67 = t18 ^ t34;
    const uint t68 = t31 ^ t35, t69 = t17 ^ t57, t70 = v[0] ^ t61, t71 = v[7] ^ t60;
    const uint t72 = t23 ^ t41, t73 = t16 ^ t32, t74 = v[7] ^ t38, t75 = t39 ^ t58;
    const uint t76 = t31 ^ t33, t77 = t46 ^ t49, t78 = v[6] ^ t73, t79 = t25 ^ t42;
    const uint t80 = t24 ^ t50;
    e[0] = v[0]; e[1] = t75; e[2] = t69; e[3] = t76; e[4] = t66; e[5] = t67;
    e[6] = t63; e[7] = t68; e[8] = t70; e[9] = t54; e[10] = t62; e[11] = t64;
    e[12] = t79; e[13] = t59; e[14] = t53; e[15] = t80; e[16] = t55; e[17] = t72;
    e[18] = t78; e[19] = t77; e[20] = t65; e[21] = t71; e[22] = t74; e[23] = v[15];
}

// Karatsuba product of two bit-sliced polynomials with N coefficients.
template <int N> struct Mul {
    static inline __attribute__((always_inline)) void
    run(thread const uint *a, thread const uint *b, thread uint *r) {
        constexpr int H = N / 2;
        uint l[N - 1], h[N - 1], m[N - 1], x[H], y[H];
        Mul<H>::run(a, b, l);
        Mul<H>::run(a + H, b + H, h);
        #pragma unroll
        for (int i = 0; i < H; ++i) {
            x[i] = a[i] ^ a[i + H];
            y[i] = b[i] ^ b[i + H];
        }
        Mul<H>::run(x, y, m);
        #pragma unroll
        for (int i = 0; i < H; ++i) r[i] = l[i];
        #pragma unroll
        for (int i = 0; i < H - 1; ++i) {
            const uint t = l[H + i] ^ h[i];
            r[H + i] = t ^ l[i] ^ m[i];
            r[N + i] = t ^ h[H + i] ^ m[H + i];
            r[N + H + i] = h[H + i];
        }
        r[N - 1] = h[H - 1] ^ l[H - 1] ^ m[H - 1];
        r[N + H - 1] = h[H - 1];
    }
};
template <> struct Mul<3> {
    static inline __attribute__((always_inline)) void
    run(thread const uint *a, thread const uint *b, thread uint *r) {
        r[0] = a[0] & b[0];
        r[1] = (a[0] & b[1]) ^ (a[1] & b[0]);
        r[2] = (a[0] & b[2]) ^ (a[1] & b[1]) ^ (a[2] & b[0]);
        r[3] = (a[1] & b[2]) ^ (a[2] & b[1]);
        r[4] = a[2] & b[2];
    }
};

// Horner in the power basis, where multiplying by s is a shift: add
// coefficient C's weights, then continue downwards. This is a recursive
// template because a loop leaves p in thread memory, which halves the speed.
// The test on the mask also keeps the compiler from batching the loads of
// several coefficients, whose results would occupy registers together.
template <int C> struct Weigh {
    static inline __attribute__((always_inline)) void
    run(device const uint4 *w, thread const uint *p, uint mask, thread uint4 &lo, thread uint2 &hi) {
        hi = (hi << 1) | uint2(lo.w, hi.x) >> 31;
        lo = (lo << 1) | uint4(0, lo.xyz >> 31);
        const uchar4 d = as_type<uchar4>(p[C]);
        if (mask) lo ^= w[d[0]] ^ w[256 + d[1]] ^ w[512 + d[2]] ^ w[768 + d[3]];
        Weigh<C - 1>::run(w, p, mask, lo, hi);
    }
};
template <> struct Weigh<-1> {
    static inline __attribute__((always_inline)) void
    run(device const uint4 *, thread const uint *, uint, thread uint4 &, thread uint2 &) {}
};

// At a mixed ternary point the embedding is the XOR of its compatible
// binary packs. RMFE is linear, so combine the packs before embedding.
inline __attribute__((always_inline)) void
mixed_value(threadgroup const uint4 *packs, uint mask, thread uint *e) {
    uint4 v[4] = {0, 0, 0, 0};
    while (mask) {
        threadgroup const uint4 *p = packs + 4 * ctz(mask);
        mask &= mask - 1;
        #pragma unroll
        for (int i = 0; i < 4; ++i) v[i] ^= p[i];
    }
    embed((thread const uint *)v, e);
}

// All 256 subset sums of each run of eight position weights.
kernel void prepare_bytes(device const uint4 *weights [[buffer(0)]],
                          device uint4 *table [[buffer(1)]],
                          uint i [[thread_position_in_grid]]) {
    uint4 sum = 0;
    #pragma unroll
    for (uint bit = 0; bit < 8; ++bit)
        sum ^= weights[(i / 256) * 8 + bit] & (0u - ((i >> bit) & 1u));
    table[i] = sum;
}

// One thread per (half, mixed point): 'slots' holds its pack mask and output
// row. Registers and L1 share storage on GPUs with dynamic caching, so an
// ordinary dispatch keeps enough threads alive to evict the weight tables.
// The driver starts a few threadgroups per core and each takes blocks from
// 'next'. Within a block all threads use the same 16 KB table row together.
kernel void skip_mixed(device const uint *planes [[buffer(0)]],
                       device const uint4 *table [[buffer(1)]],
                       constant uint2 *slots [[buffer(2)]],
                       device uint *out [[buffer(3)]],
                       device atomic_uint *next [[buffer(4)]],
                       constant uint &blocks [[buffer(5)]],
                       threadgroup uint4 *packs [[threadgroup(0)]],
                       threadgroup uint &item [[threadgroup(1)]],
                       uint t [[thread_index_in_threadgroup]],
                       uint lane [[thread_index_in_simdgroup]],
                       uint group [[simdgroup_index_in_threadgroup]],
                       uint groups [[simdgroups_per_threadgroup]]) {
    const bool live = t < 130;
    const uint2 slot = live ? slots[t] : 0;
    while (true) {
        if (t == 0) item = atomic_fetch_add_explicit(next, 1, memory_order_relaxed);
        threadgroup_barrier(mem_flags::mem_threadgroup);
        const uint block = item;
        if (block >= blocks) return;
        uint4 sum = 0;
        uint2 top = 0;
        for (uint tile = 0; tile < 10; ++tile) {
            // Five lanes of 32 positions: word w of a plane becomes the
            // 32 instance slices of packs 2w and 2w + 1.
            const uint row = (tile / 2) * 5, half_lane = tile & 1;
            threadgroup_barrier(mem_flags::mem_threadgroup);
            for (uint k = group; k < 80; k += groups) {
                const uint x = k / 16, w = k % 16;
                const uint j = (row + x) * 64 + half_lane * 32 + lane;
                ((threadgroup uint *)packs)[(x * 32 + 2 * w + lane / 16) * 16 + lane % 16] =
                    flip(planes[(block * 1600 + j) * 16 + w], lane);
            }
            threadgroup_barrier(mem_flags::mem_threadgroup);
            if (!live) continue;
            uint e[2][24];
            mixed_value(packs + 128, slot.x, e[0]);
            for (uint x = 0; x < 5; ++x) {
                const uint a = x & 1;
                mixed_value(packs + ((x + 2) % 5) * 128, slot.x, e[a ^ 1]);
                uint p[47];
                Mul<24>::run(e[a], e[a ^ 1], p);
                uint4 lo = 0;
                uint2 hi = 0;
                Weigh<46>::run(table + ((row + x) * 2 + half_lane) * 1024, p, slot.x, lo, hi);
                sum ^= lo;
                top ^= hi;
            }
        }
        // 128 weight bits times 47 product bits fit in six words.
        if (live) {
            device uint *o = out + (block * 130 + slot.y) * 6;
            #pragma unroll
            for (uint i = 0; i < 4; ++i) o[i] = sum[i];
            o[4] = top.x;
            o[5] = top.y;
        }
    }
}
