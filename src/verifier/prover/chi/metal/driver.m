// SPDX-License-Identifier: MIT OR Apache-2.0
#import <Foundation/Foundation.h>
#import <IOKit/IOKitLib.h>
#import <Metal/Metal.h>

enum { Positions = 1600, Coefficients = 32 * 47, FieldBytes = 16,
       TableEntries = (Positions / 32) * 6 * 64, Threads = 64, Mixed = 65,
       // Skip uses byte digits. A threadgroup has a thread per (half, mixed
       // point), rounded up to whole SIMD groups, and the packs of 5 x 32
       // positions. Limit concurrent groups to reduce table cache pressure.
       ByteEntries = (Positions / 8) * 256, SkipThreads = 160,
       SkipMemory = 5 * 32 * 16 * 4, SkipGroupsPerCore = 3 };
enum { Prepare, Products, Reduce, PrepareBytes, Skip, Stages };

// Only immutable pipelines, public embedding constants and the thread-safe
// command queue outlive a proof. Scratch and the rolling layer are per proof.
static id<MTLDevice> device;
static id<MTLCommandQueue> queue;
static id<MTLComputePipelineState> kernels[Stages];
static id<MTLBuffer> lut;
static unsigned cores;

// The registry count is a scheduling hint. All groups share a work queue,
// so a missing property only affects the number of concurrent groups.
static unsigned core_count(void) {
    int count = 0;
    io_service_t gpu = IOServiceGetMatchingService(MACH_PORT_NULL,
                                                  IOServiceMatching("AGXAccelerator"));
    if (gpu) {
        CFTypeRef value = IORegistryEntryCreateCFProperty(gpu, CFSTR("gpu-core-count"),
                                                          kCFAllocatorDefault, 0);
        if (value && CFGetTypeID(value) == CFNumberGetTypeID())
            CFNumberGetValue(value, kCFNumberIntType, &count);
        if (value) CFRelease(value);
        IOObjectRelease(gpu);
    }
    return count > 0 ? (unsigned)count : 16;
}

static void setup(const char *source, const char *skip, const void *embedding) {
    device = MTLCreateSystemDefaultDevice();
    if (!device.hasUnifiedMemory) return;
    cores = core_count();
    // Keep Product available if the extra Skip kernels are unsupported.
    NSString *base = [NSString stringWithUTF8String:source];
    NSString *both = [base stringByAppendingString:[NSString stringWithUTF8String:skip]];
    id<MTLLibrary> lib = [device newLibraryWithSource:both options:nil error:NULL];
    if (!lib) lib = [device newLibraryWithSource:base options:nil error:NULL];
    NSString *names[] = {@"prepare_weights", @"chi_positions", @"sum_blocks", @"prepare_bytes",
                         @"skip_mixed"};
    for (int i = 0; i < Stages; i++) {
        id<MTLFunction> fn = [lib newFunctionWithName:names[i]];
        if (fn) kernels[i] = [device newComputePipelineStateWithFunction:fn error:NULL];
        if (kernels[i].threadExecutionWidth != 32 ||
            kernels[i].maxTotalThreadsPerThreadgroup < (i == Skip ? SkipThreads : Threads) ||
            (i == Skip && kernels[i].staticThreadgroupMemoryLength + SkipMemory + 16 >
                          device.maxThreadgroupMemoryLength)) {
            kernels[i] = nil;
            if (i < PrepareBytes) return;
        }
    }
    lut = [device newBufferWithBytes:embedding length:512 * 16 options:MTLResourceStorageModeShared];
    if (lut) queue = [device newCommandQueue];
}

@interface ZLKProducts : NSObject {
@public
    id<MTLBuffer> input, weights, table, sums, eq, output;
    id<MTLBuffer> bytes, next, skipOutput;
    id<MTLCommandBuffer> pending;
    uint32_t blocks;
}
@end
@implementation ZLKProducts
@end

void *zlk_create(const char *source, const char *skip, const void *embedding,
                 size_t bytes, uint32_t blocks, void **mapping) {
    @autoreleasepool {
        static dispatch_once_t once;
        dispatch_once(&once, ^{ setup(source, skip, embedding); });
        if (!queue || bytes > device.maxBufferLength) return NULL;
        ZLKProducts *p = [ZLKProducts new];
        if (!p) return NULL;
        p->blocks = blocks;
        p->input = [device newBufferWithLength:bytes options:MTLResourceStorageModeShared];
        p->weights = [device newBufferWithLength:Positions * FieldBytes options:MTLResourceStorageModeShared];
        p->table = [device newBufferWithLength:TableEntries * FieldBytes options:MTLResourceStorageModePrivate];
        p->sums = [device newBufferWithLength:(size_t)blocks * Coefficients * FieldBytes
                                        options:MTLResourceStorageModePrivate];
        p->eq = [device newBufferWithLength:blocks * FieldBytes options:MTLResourceStorageModeShared];
        p->output = [device newBufferWithLength:Coefficients * FieldBytes options:MTLResourceStorageModeShared];
        if (!p->input.contents || !p->weights.contents || !p->table || !p->sums ||
            !p->eq.contents || !p->output.contents) return NULL;
        *mapping = p->input.contents;
        return (__bridge_retained void *)p;
    }
}

void zlk_destroy(void *handle) {
    @autoreleasepool {
        ZLKProducts *p = (__bridge_transfer ZLKProducts *)handle;
        (void)p;
    }
}

static void dispatch(id<MTLComputeCommandEncoder> enc, unsigned stage, size_t count) {
    [enc setComputePipelineState:kernels[stage]];
    [enc dispatchThreads:MTLSizeMake(count, 1, 1) threadsPerThreadgroup:MTLSizeMake(Threads, 1, 1)];
}

// Expand the position weights into a private table of subset sums.
// Dispatches are serial and buffer dependencies are tracked by Metal.
static void prepare(id<MTLComputeCommandEncoder> enc, ZLKProducts *p, const void *weights,
                    unsigned stage, id<MTLBuffer> table, size_t entries) {
    memcpy(p->weights.contents, weights, Positions * FieldBytes);
    [enc setBuffer:p->weights offset:0 atIndex:0];
    [enc setBuffer:table offset:0 atIndex:1];
    dispatch(enc, stage, entries);
    [enc setBuffer:p->input offset:0 atIndex:0];
}

bool zlk_products(void *handle, const void *weights, const void *eq,
                  void *result, double *seconds) {
    @autoreleasepool {
        ZLKProducts *p = (__bridge ZLKProducts *)handle;
        memcpy(p->eq.contents, eq, p->eq.length);
        id<MTLCommandBuffer> cmd = [queue commandBuffer];
        id<MTLComputeCommandEncoder> enc = [cmd computeCommandEncoder];
        if (!enc) return false;
        prepare(enc, p, weights, Prepare, p->table, TableEntries);
        [enc setBuffer:lut offset:0 atIndex:1];
        [enc setBuffer:p->sums offset:0 atIndex:2];
        [enc setBuffer:p->table offset:0 atIndex:3];
        dispatch(enc, Products, p->blocks * 32 * 32);
        [enc setBuffer:p->sums offset:0 atIndex:0];
        [enc setBuffer:p->eq offset:0 atIndex:1];
        [enc setBuffer:p->output offset:0 atIndex:2];
        [enc setBytes:&p->blocks length:sizeof(p->blocks) atIndex:3];
        dispatch(enc, Reduce, Coefficients * 32);
        [enc endEncoding];
        [cmd commit];
        [cmd waitUntilCompleted];
        if (cmd.status != MTLCommandBufferStatusCompleted) return false;
        *seconds = cmd.GPUEndTime - cmd.GPUStartTime;
        memcpy(result, p->output.contents, p->output.length);
        return true;
    }
}

// Each block produces two groups of 65 three-limb polynomials. Submit
// only the prefix and retain its command while the CPU processes the rest.
// 'slots' gives each thread its pack mask and its row in the block's output.
bool zlk_skip_start(void *handle, uint32_t blocks, const void *weights,
                    const uint32_t (*slots)[2]) {
    @autoreleasepool {
        ZLKProducts *p = (__bridge ZLKProducts *)handle;
        if (!kernels[PrepareBytes] || !kernels[Skip] || p->pending || !blocks ||
            blocks > p->blocks) return false;
        const size_t rows = (size_t)blocks * 2 * Mixed;
        const size_t bytes = rows * 3 * sizeof(uint64_t);
        if (p->skipOutput.length < bytes) {
            p->skipOutput = [device newBufferWithLength:bytes options:MTLResourceStorageModeShared];
        }
        if (!p->bytes) {
            p->bytes = [device newBufferWithLength:ByteEntries * FieldBytes
                                           options:MTLResourceStorageModePrivate];
            p->next = [device newBufferWithLength:sizeof(uint32_t) options:MTLResourceStorageModeShared];
        }
        if (!p->skipOutput.contents || !p->bytes || !p->next.contents) return false;
        *(uint32_t *)p->next.contents = 0;
        id<MTLCommandBuffer> cmd = [queue commandBuffer];
        id<MTLComputeCommandEncoder> enc = [cmd computeCommandEncoder];
        if (!enc) return false;
        prepare(enc, p, weights, PrepareBytes, p->bytes, ByteEntries);
        [enc setBytes:slots length:2 * Mixed * sizeof(*slots) atIndex:2];
        [enc setBuffer:p->skipOutput offset:0 atIndex:3];
        [enc setBuffer:p->next offset:0 atIndex:4];
        [enc setBytes:&blocks length:sizeof(blocks) atIndex:5];
        [enc setThreadgroupMemoryLength:SkipMemory atIndex:0];
        [enc setThreadgroupMemoryLength:16 atIndex:1];
        [enc setComputePipelineState:kernels[Skip]];
        [enc dispatchThreadgroups:MTLSizeMake(cores * SkipGroupsPerCore, 1, 1)
            threadsPerThreadgroup:MTLSizeMake(SkipThreads, 1, 1)];
        [enc endEncoding];
        [cmd commit];
        p->pending = cmd;
        return true;
    }
}

const void *zlk_skip_finish(void *handle, double *seconds) {
    @autoreleasepool {
        ZLKProducts *p = (__bridge ZLKProducts *)handle;
        id<MTLCommandBuffer> cmd = p->pending;
        [cmd waitUntilCompleted];
        p->pending = nil;
        if (cmd.status != MTLCommandBufferStatusCompleted) return NULL;
        *seconds = cmd.GPUEndTime - cmd.GPUStartTime;
        return p->skipOutput.contents;
    }
}
