// Exercise native drop resolution without creating windows or posting input events.
#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <objc/runtime.h>
#include <assert.h>

static const pid_t externalPID = 20001;
static NSPoint releasePoint;
static unsigned hits, focusReads;

static NSPoint mouse_location(Class type, SEL selector) {
    (void)type;
    (void)selector;
    return releasePoint;
}

@interface DropWindow : NSWindow
@end
@implementation DropWindow
+ (NSInteger)windowNumberAtPoint:(NSPoint)point belowWindowWithWindowNumber:(NSInteger)below {
    assert(below == 0);
    ++hits;
    if (point.x < 0) return 13;  // Display on the left.
    if (point.y < 0) return 12;  // Display below the primary one.
    if (point.x < 100) return 11;
    if (point.x < 200) return 14; // Jotiva's own window.
    if (point.x < 300) return 15; // External window with no unambiguous AX match.
    if (point.x < 400) return 16; // The hit disappeared before metadata was read.
    return 0;
}
@end

@interface DropFront : NSObject
@end
@implementation DropFront
- (pid_t)processIdentifier { return externalPID; }
- (NSRunningApplication *)frontmostApplication { return (id)self; }
@end

@interface DropWorkspace : NSWorkspace
@end
@implementation DropWorkspace
+ (NSWorkspace *)sharedWorkspace { return (id)[DropFront new]; }
@end

static NSDictionary *window_info(CGWindowID identifier) {
    return @{
        (__bridge NSString *)kCGWindowNumber: @(identifier),
        (__bridge NSString *)kCGWindowOwnerPID: @(identifier == 14 ? getpid() : externalPID),
        (__bridge NSString *)kCGWindowLayer: @0,
    };
}

static CFArrayRef test_window_list(CGWindowListOption options, CGWindowID hit) {
    if (options == kCGWindowListOptionAll) return CFBridgingRetain(@[]);
    assert(options == kCGWindowListOptionIncludingWindow && hit != 0);
    if (hit == 16) return CFBridgingRetain(@[window_info(11)]);
    return CFBridgingRetain(@[window_info(11), window_info(hit)]);
}

static NSArray<NSDictionary *> *window_identities(NSRunningApplication *app, NSArray *windows) {
    (void)app;
    (void)windows;
    return @[@{@"cgId": @11}, @{@"cgId": @12}, @{@"cgId": @13}];
}

static AXError read_focus(AXUIElementRef item, CFArrayRef attributes, AXCopyMultipleAttributeOptions options, CFArrayRef *result) {
    (void)item;
    (void)attributes;
    (void)options;
    ++focusReads;
    *result = NULL;
    return kAXErrorNoValue;
}

#define NSWindow DropWindow
#define NSWorkspace DropWorkspace
#define CGWindowListCopyWindowInfo test_window_list
#define JotWindowIdentities window_identities
#define AXIsProcessTrusted() true
#define AXUIElementCopyMultipleAttributeValues read_focus
#import "../../src-tauri/src/platform/macos/objc/host.m"

static int64_t resolve(NSPoint point, bool switched, bool cancelled) {
    releasePoint = point;
    drag_in_progress = true;
    drag_cancelled = cancelled;
    drag_target_pid = switched ? externalPID : 0;
    return jot_source_at_drop();
}

int main(void) {
    @autoreleasepool {
        method_setImplementation(class_getClassMethod(NSEvent.class, @selector(mouseLocation)), (IMP)mouse_location);
        int64_t choice = resolve(NSMakePoint(70, 280), false, false);
        assert(choice > 0 && [entry_for_choice(choice)[@"cgId"] isEqual:@11]);
        choice = resolve(NSMakePoint(70, -380), true, false);
        assert(choice > 0 && [entry_for_choice(choice)[@"cgId"] isEqual:@12]);
        choice = resolve(NSMakePoint(-380, 280), false, false);
        assert(choice > 0 && [entry_for_choice(choice)[@"cgId"] isEqual:@13]);
        assert(resolve(NSMakePoint(150, 280), false, false) == 0);
        assert(resolve(NSMakePoint(250, 280), true, false) == -2 && focusReads == 0);
        assert(resolve(NSMakePoint(350, 280), true, false) == -2 && focusReads == 0);
        assert(resolve(NSMakePoint(450, 280), false, false) == -1);
        assert(resolve(NSMakePoint(150, 280), true, false) == -2 && focusReads == 1);
        unsigned beforeCancel = hits;
        assert(resolve(NSMakePoint(70, -380), true, true) == 0 && hits == beforeCancel);
        puts("Drop point wins across displays; unknown, local, keyboard-switch and cancelled drops remain distinct.");
    }
}
