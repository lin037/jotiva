// Exercise the production credential format with an in-memory Keychain.
#import <Foundation/Foundation.h>
#import <Security/Security.h>
#import <LocalAuthentication/LocalAuthentication.h>
#include <assert.h>

static NSMutableDictionary *items;
static BOOL locked;
static NSDictionary *dictionary(CFDictionaryRef value) { return (__bridge NSDictionary *)value; }
static NSArray *identity(NSDictionary *query) {
    return @[query[(__bridge id)kSecAttrService], query[(__bridge id)kSecAttrAccount]];
}
static OSStatus fixtureLookup(CFDictionaryRef query, CFTypeRef *result) {
    NSDictionary *attrs = dictionary(query);
    LAContext *context = attrs[(__bridge id)kSecUseAuthenticationContext];
    if (context) assert(context.interactionNotAllowed);
    NSDictionary *item = items[identity(attrs)];
    if (!item) return errSecItemNotFound;
    if (locked) return errSecInteractionNotAllowed;
    if (result) *result = CFBridgingRetain(item[(__bridge id)kSecValueData]);
    return errSecSuccess;
}
static OSStatus fixtureAdd(CFDictionaryRef query, CFTypeRef *result) {
    NSDictionary *attrs = dictionary(query);
    NSArray *key = identity(attrs);
    if (items[key]) return errSecDuplicateItem;
    items[key] = attrs.mutableCopy;
    return errSecSuccess;
}
static OSStatus fixtureUpdate(CFDictionaryRef query, CFDictionaryRef attributes) {
    NSArray *key = identity(dictionary(query));
    NSMutableDictionary *item = items[key];
    if (!item) return errSecItemNotFound;
    [items removeObjectForKey:key];
    [item addEntriesFromDictionary:dictionary(attributes)];
    items[identity(item)] = item;
    return errSecSuccess;
}
static OSStatus fixtureErase(CFDictionaryRef query) {
    NSArray *key = identity(dictionary(query));
    if (!items[key]) return errSecItemNotFound;
    [items removeObjectForKey:key];
    return errSecSuccess;
}

#define SecItemCopyMatching fixtureLookup
#define SecItemAdd fixtureAdd
#define SecItemUpdate fixtureUpdate
#define SecItemDelete fixtureErase
#import "../../../src-tauri/src/platform/macos/objc/credentials.m"

int main(void) {
    @autoreleasepool {
        items = [NSMutableDictionary new];
        const char *service = "test.jot.example";
        const char *original = "https://one.invalid/classify";
        const char *other = "https://two.invalid/classify";
        assert(jot_filing_credential(service, "AI", original, 0, NULL) == 0);
        assert(jot_filing_key(service, "AI", original, "bad\r\nvalue") == -3);
        assert(jot_filing_credential(service, "AI", original, 0, NULL) == 0);
        assert(jot_filing_key(service, "AI", original, "fixture-only") == 1);
        assert(jot_filing_key(service, "AI", original, NULL) == 1);
        assert(jot_filing_key("different.app", "AI", original, NULL) == 0);
        assert(jot_filing_key(service, "AI", "https://one.invalid/other-path", NULL) == 0);
        assert(jot_filing_key(service, "AI", other, "replacement-fixture") == 1);
        assert(jot_filing_key(service, "AI", original, NULL) == 1);
        assert(jot_filing_key(service, "AI", other, NULL) == 1);
        locked = YES;
        assert(jot_filing_credential(service, "AI", original, 0, NULL) == -1);
        locked = NO;
        assert(jot_filing_credential(service, "AI", original, 2, NULL) == 0);
        assert(jot_filing_credential(service, "AI", other, 0, NULL) == 1);

        assert(jot_filing_key(service, "Images", other, NULL) == 0);
        assert(jot_filing_credential(service, "AI", other, 2, NULL) == 0);
        assert(jot_filing_key(service, "AI-Jev", original, "jev-fixture") == 1);
        assert(jot_filing_credential(service, "AI-Chat", original, 0, NULL) == 0);
        assert(jot_filing_key(service, "AI-Chat", original, "chat-fixture") == 1);
        assert(jot_filing_credential(service, "AI-Jev", original, 2, NULL) == 0);
        assert(jot_filing_credential(service, "AI-Chat", original, 0, NULL) == 1);
        assert(jot_filing_credential(service, "AI-Chat", original, 2, NULL) == 0);
        assert(jot_filing_key(service, "AI-Jev", "filing", "jev-fixture") == 1);
        assert(jot_filing_key(service, "AI-Jev", original, NULL) == 0);
        assert(jot_filing_key(service, "AI-Chat", "filing", NULL) == 0);
        assert(jot_filing_key(service, "AI-Chat", "filing", "chat-fixture") == 1);
        assert(jot_filing_credential(service, "AI-Jev", "filing", 2, NULL) == 0);
        assert(jot_filing_credential(service, "AI-Chat", "filing", 0, NULL) == 1);
        assert(jot_filing_credential(service, "AI-Chat", "filing", 2, NULL) == 0);
        assert(!items.count);
    }
}
