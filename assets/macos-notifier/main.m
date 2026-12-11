// MercuryNotifier: minimal notification emitter so macOS shows the Mercury icon.
// CLI subset compatible with terminal-notifier: -title T -message M [-activate BUNDLE_ID].
// Clicking a banner relaunches this bundle; the delegate then activates BUNDLE_ID.
#import <Cocoa/Cocoa.h>

@interface Delegate : NSObject <NSApplicationDelegate, NSUserNotificationCenterDelegate>
@end

@implementation Delegate
- (BOOL)userNotificationCenter:(NSUserNotificationCenter *)c shouldPresentNotification:(NSUserNotification *)n {
    return YES;
}

- (void)userNotificationCenter:(NSUserNotificationCenter *)c didActivateNotification:(NSUserNotification *)n {
    NSString *bundleId = n.userInfo[@"activate"];
    if (bundleId.length) {
        NSURL *url = [[NSWorkspace sharedWorkspace] URLForApplicationWithBundleIdentifier:bundleId];
        if (url) [[NSWorkspace sharedWorkspace] openApplicationAtURL:url
                                                       configuration:[NSWorkspaceOpenConfiguration configuration]
                                                   completionHandler:nil];
    }
    [c removeDeliveredNotification:n];
    exit(0);
}

- (void)applicationDidFinishLaunching:(NSNotification *)note {
    NSUserNotificationCenter *center = [NSUserNotificationCenter defaultUserNotificationCenter];
    center.delegate = self;
    NSArray<NSString *> *args = NSProcessInfo.processInfo.arguments;
    NSString *title = nil, *message = @"", *activate = nil;
    for (NSUInteger i = 1; i + 1 < args.count; i += 2) {
        if ([args[i] isEqualToString:@"-title"]) title = args[i + 1];
        else if ([args[i] isEqualToString:@"-message"]) message = args[i + 1];
        else if ([args[i] isEqualToString:@"-activate"]) activate = args[i + 1];
    }
    if (!title) {
        // Relaunched by a notification click: wait briefly for didActivateNotification.
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{ exit(0); });
        return;
    }
    NSUserNotification *n = [NSUserNotification new];
    n.title = title;
    n.informativeText = message;
    if (activate) n.userInfo = @{@"activate": activate};
    [center deliverNotification:n];
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 1 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{ exit(0); });
}
@end

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        NSApplication *app = [NSApplication sharedApplication];
        [app setActivationPolicy:NSApplicationActivationPolicyAccessory];
        Delegate *delegate = [Delegate new];
        app.delegate = delegate;
        [app run];
    }
    return 0;
}
