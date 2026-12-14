#import <AVFoundation/AVFoundation.h>
#include <os/lock.h>
#include <stdlib.h>
#include <time.h>
#include "macos_capture.h"

enum { CaptureSeconds = 30, MaxSampleRate = 192000, MaxChannels = 32 };

@interface MercuryCaptureSession : NSObject {
    os_unfair_lock _lock;
    BOOL _accepting;
    float *_samples;
    size_t _frames;
    size_t _frameLimit;
    double _sampleRate;
    AVAudioChannelCount _channels;
    uint64_t _deadline;
    dispatch_queue_t _control;
    AVAudioEngine *_engine;
    AVAudioInputNode *_tappedInput;
}
- (instancetype)initWithFormat:(AVAudioFormat *)format frameLimit:(size_t)frameLimit
                     timeLimit:(uint64_t)timeLimit;
- (void)append:(AVAudioPCMBuffer *)buffer;
- (BOOL)startEngine:(AVAudioEngine *)engine input:(AVAudioInputNode *)input;
- (void)armDeadline;
- (MercuryMacPCM)finishOnControlQueueDiscarding:(BOOL)discard;
- (MercuryMacPCM)finishDiscarding:(BOOL)discard;
@end

@implementation MercuryCaptureSession
- (instancetype)initWithFormat:(AVAudioFormat *)format frameLimit:(size_t)frameLimit
                     timeLimit:(uint64_t)timeLimit {
    self = [super init];
    if (!self) return nil;
    _samples = calloc(frameLimit, sizeof(*_samples));
    if (!_samples) return nil;
    _lock = OS_UNFAIR_LOCK_INIT;
    _accepting = YES;
    _frameLimit = frameLimit;
    _sampleRate = format.sampleRate;
    _channels = format.channelCount;
    _deadline = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) + timeLimit;
    _control = dispatch_queue_create("mercury.voice.capture", DISPATCH_QUEUE_SERIAL);
    return self;
}

- (void)append:(AVAudioPCMBuffer *)buffer {
    // The audio callback never waits for the control path or allocates PCM.
    float *const *channels = buffer.floatChannelData;
    if (!channels || buffer.format.channelCount != _channels ||
        buffer.format.sampleRate != _sampleRate || !os_unfair_lock_trylock(&_lock)) return;
    if (_accepting && clock_gettime_nsec_np(CLOCK_UPTIME_RAW) < _deadline) {
        size_t count = MIN(buffer.frameLength, _frameLimit - _frames);
        NSUInteger stride = buffer.stride;
        for (size_t frame = 0; frame < count; frame++) {
            float sum = 0;
            for (AVAudioChannelCount ch = 0; ch < _channels; ch++) {
                sum += channels[ch][frame * stride];
            }
            _samples[_frames + frame] = sum / _channels;
        }
        _frames += count;
    }
    os_unfair_lock_unlock(&_lock);
}

- (BOOL)startEngine:(AVAudioEngine *)engine input:(AVAudioInputNode *)input {
    _engine = engine;
    __weak MercuryCaptureSession *weakSession = self;
    // Use the original tap API to support SDKs and systems predating macOS 27.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
    [input installTapOnBus:0 bufferSize:(AVAudioFrameCount)(_sampleRate / 5) format:nil
                     block:^(AVAudioPCMBuffer *buffer, AVAudioTime *when) {
        (void)when;
        [weakSession append:buffer];
    }];
#pragma clang diagnostic pop
    _tappedInput = input;
    return [engine startAndReturnError:NULL];
}

- (void)armDeadline {
    uint64_t now = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    int64_t remaining = now < _deadline ? (int64_t)(_deadline - now) : 0;
    __weak MercuryCaptureSession *weakSession = self;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, remaining), _control, ^{
        [weakSession finishOnControlQueueDiscarding:NO];
    });
}

- (MercuryMacPCM)finishOnControlQueueDiscarding:(BOOL)discard {
    os_unfair_lock_lock(&_lock);
    _accepting = NO;
    if (discard) {
        free(_samples);
        _samples = NULL;
        _frames = 0;
    }
    MercuryMacPCM result = {_frames ? _samples : NULL, _frames, _sampleRate};
    os_unfair_lock_unlock(&_lock);
    // Never hold the PCM lock while AVAudioEngine tears down the callback.
    [_tappedInput removeTapOnBus:0];
    [_engine stop];
    _tappedInput = nil;
    _engine = nil;
    return result;
}

- (MercuryMacPCM)finishDiscarding:(BOOL)discard {
    __block MercuryMacPCM result = {0};
    dispatch_sync(_control, ^{
        result = [self finishOnControlQueueDiscarding:discard];
    });
    return result;
}

- (void)dealloc {
    free(_samples);
}
@end

static BOOL hasUsageDescription(void) {
    id description = [NSBundle.mainBundle objectForInfoDictionaryKey:@"NSMicrophoneUsageDescription"];
    return [description isKindOfClass:NSString.class] && [description length] > 0;
}

MercuryMacCaptureStatus mercury_mac_capture_permission_status(void) {
    @autoreleasepool {
        if (@available(macOS 10.14, *)) {
            switch ([AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio]) {
                case AVAuthorizationStatusAuthorized: return MERCURY_MAC_CAPTURE_OK;
                case AVAuthorizationStatusNotDetermined: return MERCURY_MAC_CAPTURE_PERMISSION_REQUIRED;
                default: break;
            }
        }
        return MERCURY_MAC_CAPTURE_PERMISSION_UNAVAILABLE;
    }
}

MercuryMacCaptureStatus mercury_mac_capture_request_permission(void) {
    @autoreleasepool {
        MercuryMacCaptureStatus status = mercury_mac_capture_permission_status();
        if (status != MERCURY_MAC_CAPTURE_PERMISSION_REQUIRED) return status;
        if (!hasUsageDescription()) return MERCURY_MAC_CAPTURE_MISSING_USAGE_DESCRIPTION;
        if (@available(macOS 10.14, *)) {
            [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL granted) {
                (void)granted;
            }];
            return MERCURY_MAC_CAPTURE_OK;
        }
        return MERCURY_MAC_CAPTURE_PERMISSION_UNAVAILABLE;
    }
}

MercuryMacCaptureStatus mercury_mac_capture_start(MercuryMacCapture **out) {
    if (!out) return MERCURY_MAC_CAPTURE_UNAVAILABLE;
    *out = NULL;
    @autoreleasepool {
        MercuryMacCaptureStatus status = mercury_mac_capture_permission_status();
        if (status != MERCURY_MAC_CAPTURE_OK) return status;
        if (!hasUsageDescription()) return MERCURY_MAC_CAPTURE_MISSING_USAGE_DESCRIPTION;
        MercuryCaptureSession *session = nil;
        @try {
            AVAudioEngine *engine = [[AVAudioEngine alloc] init];
            AVAudioInputNode *input = engine.inputNode;
            AVAudioFormat *format = [input outputFormatForBus:0];
            double rate = format.sampleRate;
            if (!(rate >= 1 && rate <= MaxSampleRate) || format.channelCount == 0 ||
                format.channelCount > MaxChannels || format.commonFormat != AVAudioPCMFormatFloat32) {
                return MERCURY_MAC_CAPTURE_UNAVAILABLE;
            }
            session = [[MercuryCaptureSession alloc] initWithFormat:format
                frameLimit:(size_t)(CaptureSeconds * rate) timeLimit:CaptureSeconds * NSEC_PER_SEC];
            if ([session startEngine:engine input:input]) {
                [session armDeadline];
                *out = (__bridge_retained void *)session;
                return MERCURY_MAC_CAPTURE_OK;
            }
        } @catch (NSException *exception) {
            // A device/format change can make AVAudioEngine reject tap setup.
            (void)exception;
        }
        [session finishDiscarding:YES];
        return MERCURY_MAC_CAPTURE_UNAVAILABLE;
    }
}

MercuryMacPCM mercury_mac_capture_stop(MercuryMacCapture *handle) {
    if (!handle) return (MercuryMacPCM){0};
    MercuryCaptureSession *session = (__bridge MercuryCaptureSession *)(void *)handle;
    return [session finishDiscarding:NO];
}

void mercury_mac_capture_cancel(MercuryMacCapture *handle) {
    MercuryCaptureSession *session = (__bridge MercuryCaptureSession *)(void *)handle;
    [session finishDiscarding:YES];
}

void mercury_mac_capture_destroy(MercuryMacCapture *handle) {
    MercuryCaptureSession *session = (__bridge_transfer MercuryCaptureSession *)(void *)handle;
    [session finishDiscarding:YES];
}
