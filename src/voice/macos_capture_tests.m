// Standalone synthetic test: no engine or TCC call. Import the implementation
// to exercise its private tap sink and deadline without exposing test hooks.
#import "macos_capture.m"
#include <assert.h>
#include <stdio.h>
#include <unistd.h>

@interface SyntheticCapture : MercuryCaptureSession
- (BOOL)isAccepting;
@end

@implementation SyntheticCapture
- (BOOL)isAccepting {
    os_unfair_lock_lock(&_lock);
    BOOL accepting = _accepting;
    os_unfair_lock_unlock(&_lock);
    return accepting;
}
@end

static AVAudioPCMBuffer *fixture(BOOL interleaved) {
    AVAudioFormat *format = [[AVAudioFormat alloc] initWithCommonFormat:AVAudioPCMFormatFloat32
        sampleRate:48000 channels:2 interleaved:interleaved];
    AVAudioPCMBuffer *pcm = [[AVAudioPCMBuffer alloc] initWithPCMFormat:format frameCapacity:3];
    pcm.frameLength = 3;
    float *const *channels = pcm.floatChannelData;
    NSUInteger stride = pcm.stride;
    channels[0][0] = 0.5f;
    channels[1][0] = -0.5f;
    channels[0][stride] = 0.5f;
    channels[1][stride] = 1.0f;
    channels[0][2 * stride] = -1.0f;
    channels[1][2 * stride] = -1.0f;
    return pcm;
}

static void test_stop_returns_mono_and_caps_frames(BOOL interleaved) {
    AVAudioPCMBuffer *pcm = fixture(interleaved);
    MercuryCaptureSession *capture = [[MercuryCaptureSession alloc] initWithFormat:pcm.format frameLimit:4
        timeLimit:NSEC_PER_SEC];
    MercuryMacCapture *handle = (__bridge_retained void *)capture;
    [capture append:pcm];
    [capture append:pcm];
    MercuryMacPCM result = mercury_mac_capture_stop(handle);
    assert(result.frames == 4);
    assert(result.sample_rate == 48000);
    assert(result.samples[0] == 0 && result.samples[1] == 0.75f);
    assert(result.samples[2] == -1.0f && result.samples[3] == 0);
    [capture append:pcm];
    assert(mercury_mac_capture_stop(handle).samples == result.samples);
    mercury_mac_capture_destroy(handle);
}

static void test_cancel_discards_partial_recording(void) {
    AVAudioPCMBuffer *pcm = fixture(NO);
    MercuryCaptureSession *capture = [[MercuryCaptureSession alloc]
        initWithFormat:pcm.format frameLimit:10 timeLimit:NSEC_PER_SEC];
    MercuryMacCapture *handle = (__bridge_retained void *)capture;
    [capture append:pcm];
    mercury_mac_capture_cancel(handle);
    [capture append:pcm];
    MercuryMacPCM result = mercury_mac_capture_stop(handle);
    assert(result.frames == 0 && result.samples == NULL);
    mercury_mac_capture_destroy(handle);
}

static void test_deadline_stops_without_caller_and_keeps_pcm(void) {
    AVAudioPCMBuffer *pcm = fixture(NO);
    SyntheticCapture *capture = [[SyntheticCapture alloc]
        initWithFormat:pcm.format frameLimit:10 timeLimit:100 * NSEC_PER_MSEC];
    MercuryMacCapture *handle = (__bridge_retained void *)capture;
    [capture append:pcm];
    [capture armDeadline];
    uint64_t testDeadline = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) + 2 * NSEC_PER_SEC;
    while ([capture isAccepting] && clock_gettime_nsec_np(CLOCK_UPTIME_RAW) < testDeadline) {
        usleep(1000);
    }
    assert(![capture isAccepting]);
    [capture append:pcm];
    MercuryMacPCM result = mercury_mac_capture_stop(handle);
    assert(result.frames == 3 && result.samples[1] == 0.75f);
    mercury_mac_capture_destroy(handle);
}

static void test_expired_callback_drops_pcm_even_before_timer_runs(void) {
    AVAudioPCMBuffer *pcm = fixture(NO);
    MercuryCaptureSession *capture = [[MercuryCaptureSession alloc]
        initWithFormat:pcm.format frameLimit:10 timeLimit:0];
    MercuryMacCapture *handle = (__bridge_retained void *)capture;
    [capture append:pcm];
    MercuryMacPCM result = mercury_mac_capture_stop(handle);
    assert(result.frames == 0 && result.samples == NULL);
    mercury_mac_capture_destroy(handle);
}

static void test_stop_does_not_accept_later_buffers(void) {
    AVAudioPCMBuffer *pcm = fixture(NO);
    MercuryCaptureSession *capture = [[MercuryCaptureSession alloc]
        initWithFormat:pcm.format frameLimit:10 timeLimit:NSEC_PER_SEC];
    MercuryMacCapture *handle = (__bridge_retained void *)capture;
    [capture append:pcm];
    MercuryMacPCM first = mercury_mac_capture_stop(handle);
    [capture append:pcm];
    MercuryMacPCM second = mercury_mac_capture_stop(handle);
    assert(first.frames == 3 && second.frames == first.frames && second.samples == first.samples);
    mercury_mac_capture_destroy(handle);
}

int main(void) {
    @autoreleasepool {
        test_stop_returns_mono_and_caps_frames(NO);
        test_stop_returns_mono_and_caps_frames(YES);
        puts("ok: stop, planar/interleaved downmix and frame cap");
        test_cancel_discards_partial_recording();
        puts("ok: cancel discards audio and rejects later buffers");
        test_deadline_stops_without_caller_and_keeps_pcm();
        puts("ok: deadline closes capture and preserves recorded PCM");
        test_expired_callback_drops_pcm_even_before_timer_runs();
        puts("ok: expired callback drops PCM independently of the timer");
        test_stop_does_not_accept_later_buffers();
        puts("ok: repeated stop returns the same partial PCM");
    }
}
