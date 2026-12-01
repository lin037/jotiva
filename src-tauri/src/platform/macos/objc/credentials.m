#import <AppKit/AppKit.h>
#import <Security/Security.h>
#import <LocalAuthentication/LocalAuthentication.h>
static NSDictionary *keyQuery(const char *service, const char *scope, NSString *endpoint) {
    NSString *name = [NSString stringWithUTF8String:scope];
    return @{ (__bridge id)kSecClass: (__bridge id)kSecClassGenericPassword,
              (__bridge id)kSecAttrService: [NSString stringWithUTF8String:service],
              (__bridge id)kSecAttrAccount: [NSString stringWithFormat:@"%@ %@", name, endpoint] };
}

static BOOL validKey(NSString *key) {
    if (!key.length) return NO;
    for (NSUInteger i = 0; i < key.length; ++i) {
        unichar c = [key characterAtIndex:i];
        if (c < 0x21 || c > 0x7e) return NO;
    }
    return YES;
}

// A key belongs to the exact URL it was supplied for. Old unscoped credentials
// cannot authenticate to a new address. The WebView sees only their presence.
static OSStatus readKey(NSDictionary *query, NSString *endpoint, BOOL interactive, NSString **key) {
    NSMutableDictionary *lookup = query.mutableCopy;
    lookup[(__bridge id)kSecReturnData] = @YES;
    if (!interactive) {
        LAContext *context = [LAContext new];
        context.interactionNotAllowed = YES;
        lookup[(__bridge id)kSecUseAuthenticationContext] = context;
    }
    CFTypeRef found = NULL;
    OSStatus code = SecItemCopyMatching((__bridge CFDictionaryRef)lookup, &found);
    if (code != errSecSuccess) return code;
    NSData *data = CFBridgingRelease(found);
    if (![data isKindOfClass:NSData.class]) return errSecItemNotFound;
    id record = [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL];
    if (![record isKindOfClass:NSDictionary.class] || ![record[@"endpoint"] isEqual:endpoint]
        || ![record[@"key"] isKindOfClass:NSString.class] || !validKey(record[@"key"])) return errSecItemNotFound;
    *key = record[@"key"];
    return errSecSuccess;
}

static int jot_filing_key(const char *service, const char *scope, const char *endpoint, const char *key) {
    @autoreleasepool {
        NSString *url = [NSString stringWithUTF8String:endpoint];
        NSDictionary *query = keyQuery(service, scope, url);
        if (!key) {
            NSString *existing = nil;
            OSStatus code = readKey(query, url, NO, &existing);
            return code == errSecSuccess ? 1 : code == errSecItemNotFound ? 0 : -1;
        }
        if (!*key) {
            OSStatus code = SecItemDelete((__bridge CFDictionaryRef)query);
            return code == errSecSuccess || code == errSecItemNotFound ? 0 : -1;
        }
        NSString *secret = [NSString stringWithUTF8String:key];
        if (!validKey(secret)) return -3;
        NSDictionary *record = @{ @"endpoint": url, @"key": secret };
        NSData *data = [NSJSONSerialization dataWithJSONObject:record options:0 error:NULL];
        if (!data) return -1;
        NSDictionary *update = @{ (__bridge id)kSecValueData: data,
                                  (__bridge id)kSecAttrLabel: [@"Jotiva · " stringByAppendingString:[NSString stringWithUTF8String:scope]] };
        OSStatus code = SecItemUpdate((__bridge CFDictionaryRef)query, (__bridge CFDictionaryRef)update);
        if (code == errSecItemNotFound) {
            NSMutableDictionary *item = query.mutableCopy;
            [item addEntriesFromDictionary:update];
            code = SecItemAdd((__bridge CFDictionaryRef)item, NULL);
        }
        return code == errSecSuccess ? 1 : -1;
    }
}

// Only presence, cancellation or success crosses the settings IPC boundary.
int jot_filing_credential(const char *service, const char *scope, const char *endpoint, int action, const char *const *labels) {
    @autoreleasepool {
        if (action == 0) return jot_filing_key(service, scope, endpoint, NULL);
        if (action == 2) return jot_filing_key(service, scope, endpoint, "");
        if (action != 1) return -1;
        __block NSString *secret = nil;
        void (^prompt)(void) = ^{
            NSAlert *alert = [NSAlert new];
            alert.messageText = [NSString stringWithUTF8String:labels[0]];
            alert.informativeText = [NSString stringWithFormat:@"%@\n\n%@", [NSString stringWithUTF8String:labels[1]], [NSString stringWithUTF8String:endpoint]];
            NSSecureTextField *field = [[NSSecureTextField alloc] initWithFrame:NSMakeRect(0, 0, 340, 24)];
            field.placeholderString = [NSString stringWithUTF8String:labels[2]];
            [field setAccessibilityLabel:field.placeholderString];
            alert.accessoryView = field;
            [alert addButtonWithTitle:[NSString stringWithUTF8String:labels[3]]];
            [alert addButtonWithTitle:[NSString stringWithUTF8String:labels[4]]].keyEquivalent = @"\e";
            alert.window.initialFirstResponder = field;
            if ([alert runModal] == NSAlertFirstButtonReturn) secret = field.stringValue;
            field.stringValue = @"";
        };
        if ([NSThread isMainThread]) prompt();
        else dispatch_sync(dispatch_get_main_queue(), prompt);
        if (!secret) return -2;
        if (!validKey(secret)) return -3;
        return jot_filing_key(service, scope, endpoint, secret.UTF8String);
    }
}

int jot_read_endpoint_key(const char *service, const char *scope, const char *endpoint, char **out) {
    @autoreleasepool {
        NSString *value = nil;
        OSStatus status = readKey(keyQuery(service, scope, [NSString stringWithUTF8String:endpoint]), [NSString stringWithUTF8String:endpoint], YES, &value);
        if (status == errSecItemNotFound) return 0;
        if (status != errSecSuccess) return -1;
        *out = strdup(value.UTF8String);
        return *out ? 1 : -1;
    }
}
