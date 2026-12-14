#ifndef MERCURY_MACOS_CAPTURE_H
#define MERCURY_MACOS_CAPTURE_H

#include <stddef.h>
#include <stdint.h>

typedef struct MercuryMacCapture MercuryMacCapture;

typedef int32_t MercuryMacCaptureStatus;
enum {
    MERCURY_MAC_CAPTURE_OK = 0,
    MERCURY_MAC_CAPTURE_PERMISSION_REQUIRED,
    MERCURY_MAC_CAPTURE_PERMISSION_UNAVAILABLE,
    MERCURY_MAC_CAPTURE_MISSING_USAGE_DESCRIPTION,
    MERCURY_MAC_CAPTURE_UNAVAILABLE,
};

typedef struct {
    const float *samples;
    size_t frames;
    double sample_rate;
} MercuryMacPCM;

// Non-prompting status; OK means authorized. Call request_permission only in
// response to a user action. It returns immediately; poll status for the result.
MercuryMacCaptureStatus mercury_mac_capture_permission_status(void);
MercuryMacCaptureStatus mercury_mac_capture_request_permission(void);

// Opens the input only when already authorized; never prompts. On failure
// *out is NULL. Successful sessions stop collecting automatically at 30 s.
MercuryMacCaptureStatus mercury_mac_capture_start(MercuryMacCapture **out);

// Serialize operations on a handle and destroy it once. Stop returns borrowed
// mono float32 PCM at the native rate, stable until cancel/destroy. An empty
// result has samples == NULL; an already canceled session cannot return audio.
MercuryMacPCM mercury_mac_capture_stop(MercuryMacCapture *handle);
void mercury_mac_capture_cancel(MercuryMacCapture *handle);
void mercury_mac_capture_destroy(MercuryMacCapture *handle);

#endif
