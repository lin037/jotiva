#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>

bool JotWindowCoveredByApp(CGRect document, pid_t target, pid_t source, NSArray *windows);
NSString *JotApplicationKey(NSRunningApplication *app);
NSArray<NSDictionary *> *JotWindowIdentities(NSRunningApplication *app, NSArray *cgWindows);
NSArray *JotSystemWindows(CGWindowListOption options);

NSMutableDictionary *JotRecoveryMatches(NSDictionary *specs, NSArray *rows, NSMutableDictionary *initialWindows,
    NSMutableDictionary *createdWindows);
