#import <AppKit/AppKit.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import <WebKit/WebKit.h>

@interface JotMenuSelection : NSObject
@property(nonatomic) NSInteger index;
@end

@implementation JotMenuSelection
- (void)choose:(NSMenuItem *)sender { self.index = sender.tag; }
@end

NSInteger jot_popup_menu(void *pointer, const char *const *labels, size_t count, NSInteger checkedIndex, double x, double y) {
    NSWindow *window = (__bridge NSWindow *)pointer;
    NSView *view = window.contentView;
    JotMenuSelection *selection = [JotMenuSelection new];
    selection.index = -1;
    NSMenu *menu = [NSMenu new];
    for (size_t i = 0; i < count; i++) {
        if (!labels[i]) {
            [menu addItem:NSMenuItem.separatorItem];
            continue;
        }
        NSMenuItem *item = [menu addItemWithTitle:[NSString stringWithUTF8String:labels[i]]
                                           action:@selector(choose:) keyEquivalent:@""];
        item.tag = i;
        if ((NSInteger)i == checkedIndex) item.state = NSControlStateValueOn;
        item.target = selection;
    }
    NSPoint point = NSMakePoint(x, view.isFlipped ? y : NSHeight(view.bounds) - y);
    [menu popUpMenuPositioningItem:nil atLocation:point inView:view];
    return selection.index;
}

bool jot_copy_text(const char *text) {
    NSPasteboard *clipboard = NSPasteboard.generalPasteboard;
    [clipboard clearContents];
    return [clipboard setString:[NSString stringWithUTF8String:text] forType:NSPasteboardTypeString];
}

typedef void (*JotPDFCompletion)(void *, bool);

@interface JotPDFExport : NSObject
@property(nonatomic) JotPDFCompletion complete;
@property(nonatomic) void *reply;
@end

@implementation JotPDFExport
- (void)operation:(NSPrintOperation *)operation finished:(BOOL)success context:(void *)context {
    JotPDFExport *job = (__bridge_transfer JotPDFExport *)context;
    job.complete(job.reply, success);
}
@end

bool jot_export_pdf(void *pointer, const char *path, double width, double height,
                    void *reply, JotPDFCompletion complete) {
    WKWebView *view = (__bridge WKWebView *)pointer;
    if (!view.window) return false;
    NSPrintInfo *info = [NSPrintInfo new];
    const double points = 72.0 / 25.4;
    info.paperSize = NSMakeSize(MIN(width, height) * points, MAX(width, height) * points);
    info.orientation = width > height ? NSPaperOrientationLandscape : NSPaperOrientationPortrait;
    info.topMargin = info.rightMargin = info.bottomMargin = info.leftMargin = 0;
    info.verticallyCentered = NO;
    info.jobDisposition = NSPrintSaveJob;
    info.dictionary[NSPrintJobSavingURL] = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:NO relativeToURL:nil];
    NSPrintOperation *operation = [view printOperationWithPrintInfo:info];
    if (!operation) return false;
    operation.showsPrintPanel = NO;
    operation.showsProgressPanel = NO;
    // WebKit needs the main run loop to receive its page count before drawing.
    operation.canSpawnSeparateThread = YES;
    JotPDFExport *job = [JotPDFExport new];
    job.reply = reply;
    job.complete = complete;
    void *context = (__bridge_retained void *)job;
    @try {
        [operation runOperationModalForWindow:view.window delegate:job
                               didRunSelector:@selector(operation:finished:context:) contextInfo:context];
    } @catch (NSException *error) {
        NSLog(@"Jotiva PDF operation: %@", error.reason);
        CFRelease(context);
        return false;
    }
    return true;
}

// Called on the AppKit event loop for the single File > Close command.
bool jot_close_key_window(void *tabbedWorkspace) {
    NSWindow *key = NSApp.keyWindow;
    if (key && key == (__bridge NSWindow *)tabbedWorkspace && !key.attachedSheet && !NSApp.modalWindow) {
        return true;
    }
    [NSApp sendAction:@selector(performClose:) to:nil from:nil];
    return false;
}

double jot_system_font_size(void) {
    return [NSFont preferredFontForTextStyle:NSFontTextStyleBody options:@{}].pointSize;
}

static NSMapTable<NSWindow *, NSNumber *> *quickWindows;
// AX and Rust placement use global top-left points. Commit frame and display together in AppKit points.
static void arrangeDocuments(NSWindow *left, NSWindow *right, NSScreen *screen) {
    for (NSWindow *window in @[left,right]) {
        if (window.styleMask & NSWindowStyleMaskFullScreen) {
            __block id observer = [NSNotificationCenter.defaultCenter addObserverForName:NSWindowDidExitFullScreenNotification
                object:window queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *event) {
                    (void)event;
                    [NSNotificationCenter.defaultCenter removeObserver:observer];
                    if (left.isVisible && right.isVisible) arrangeDocuments(left, right, screen);
                }];
            [window toggleFullScreen:nil];
            return;
        }
    }
    NSRect frame = screen.visibleFrame, a, b;
    NSDivideRect(frame, &a, &b, floor(NSWidth(frame)/2), NSMinXEdge);
    [left setFrame:a display:YES];
    [right setFrame:b display:YES];
    [left orderFront:nil];
    [right makeKeyAndOrderFront:nil];
}

void jot_tile_documents(void *caller, void *left, void *right) {
    arrangeDocuments((__bridge NSWindow *)left, (__bridge NSWindow *)right, ((__bridge NSWindow *)caller).screen ?: NSScreen.mainScreen);
}

void jot_center_over(void *pointer, void *ownerPointer) {
    NSWindow *window = (__bridge NSWindow *)pointer;
    NSWindow *owner = (__bridge NSWindow *)ownerPointer;
    NSRect frame = window.frame;
    NSRect anchor = owner.frame;
    frame.origin.x = NSMidX(anchor) - NSWidth(frame) / 2;
    frame.origin.y = NSMidY(anchor) - NSHeight(frame) / 2;
    if (owner.screen) {
        NSRect work = owner.screen.visibleFrame;
        frame.origin.x = MAX(NSMinX(work), MIN(frame.origin.x, NSMaxX(work) - NSWidth(frame)));
        frame.origin.y = MAX(NSMinY(work), MIN(frame.origin.y, NSMaxY(work) - NSHeight(frame)));
    }
    [window setFrameOrigin:frame.origin];
}

static __weak NSWindow *requestedNote;

bool jot_activating_note(void) { return requestedNote != nil; }

static void completeNoteFocus(void) {
    NSWindow *note = requestedNote;
    requestedNote = nil;
    if (note.visible && note.onActiveSpace && NSApp.active) [note makeKeyAndOrderFront:nil];
}

void jot_focus_note(void *pointer, bool moveToHostSpace) {
    NSWindow *window = (__bridge NSWindow *)pointer;
    [window orderFrontRegardless];
    requestedNote = window;
    if (NSApp.active) {
        completeNoteFocus();
    } else {
        [window makeMainWindow];
        [window makeKeyWindow];
        if (moveToHostSpace) {
            [NSApp activateIgnoringOtherApps:YES];
        } else {
            [NSApp activate];
        }
    }
}

void jot_note_spaces(void *pointer, bool followsSpaces) {
    NSWindow *window = (__bridge NSWindow *)pointer;
    NSWindowCollectionBehavior behavior = window.collectionBehavior &
        ~(NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorMoveToActiveSpace |
          NSWindowCollectionBehaviorFullScreenPrimary | NSWindowCollectionBehaviorFullScreenNone |
          NSWindowCollectionBehaviorPrimary | NSWindowCollectionBehaviorAuxiliary | NSWindowCollectionBehaviorCanJoinAllApplications);
    behavior |= NSWindowCollectionBehaviorFullScreenAuxiliary;
    if (followsSpaces) behavior |= NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorCanJoinAllApplications;
    if (window.collectionBehavior != behavior) window.collectionBehavior = behavior;
}

void jot_place_note(void *pointer, double x, double y, double width, double height, bool followsSpaces) {
    NSWindow *window = (__bridge NSWindow *)pointer;
    jot_note_spaces(pointer, followsSpaces);
    NSRect frame = [window frameRectForContentRect:NSMakeRect(0, 0, width, height)];
    frame.origin = NSMakePoint(x, NSMaxY(NSScreen.screens.firstObject.frame) - y - NSHeight(frame));
    if (!NSEqualRects(window.frame, frame)) [window setFrame:frame display:YES animate:NO];
}

void jot_configure_quick_titlebar(void *pointer, uint64_t note, void (*resized)(uint64_t, double, double, double, double)) {
    NSWindow *window = (__bridge NSWindow *)pointer;
    [window standardWindowButton:NSWindowMiniaturizeButton].hidden = YES;
    [window standardWindowButton:NSWindowZoomButton].hidden = YES;
    window.tabbingMode = NSWindowTabbingModeDisallowed;
    window.titlebarSeparatorStyle = NSTitlebarSeparatorStyleNone;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        void (^settled)(NSNotification *) = ^(NSNotification *event) {
            (void)event;
            if (requestedNote) dispatch_async(dispatch_get_main_queue(), ^{ completeNoteFocus(); });
        };
        [NSNotificationCenter.defaultCenter addObserverForName:NSApplicationDidBecomeActiveNotification object:NSApp queue:nil usingBlock:settled];
        [NSNotificationCenter.defaultCenter addObserverForName:NSApplicationDidResignActiveNotification object:NSApp queue:nil usingBlock:^(NSNotification *event) {
            (void)event;
            requestedNote = nil;
        }];
        quickWindows = [NSMapTable weakToStrongObjectsMapTable];
        [NSNotificationCenter.defaultCenter addObserverForName:NSWindowDidEndLiveResizeNotification object:nil
            queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *event) {
                NSWindow *current = event.object;
                NSNumber *windowNote = [quickWindows objectForKey:current];
                if (!windowNote) return;
                NSRect frame = current.frame;
                NSSize size = current.contentView.bounds.size;
                resized(windowNote.unsignedLongLongValue, frame.origin.x, NSMaxY(NSScreen.screens.firstObject.frame) - NSMaxY(frame), size.width, size.height);
            }];
    });
    [quickWindows setObject:@(note) forKey:window];
}

// WebKit's HTML drop supplies names but intentionally hides absolute paths.
// Read the corresponding file URLs from this drag, leaving the general clipboard alone.
char *jot_pasteboard_file_paths(bool dragging) {
    NSPasteboard *board = dragging ? [NSPasteboard pasteboardWithName:NSPasteboardNameDrag] : NSPasteboard.generalPasteboard;
    NSArray<NSURL *> *files = [board readObjectsForClasses:@[NSURL.class]
        options:@{NSPasteboardURLReadingFileURLsOnlyKey: @YES}];
    NSMutableArray<NSString *> *paths = [NSMutableArray array];
    for (NSURL *file in files) {
        NSString *path = file.filePathURL.path;
        if (path) [paths addObject:path];
    }
    NSData *data = [NSJSONSerialization dataWithJSONObject:paths options:0 error:nil];
    return strdup([[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding].UTF8String);
}

char *jot_choose_folder(void) {
    NSOpenPanel *panel = [NSOpenPanel openPanel];
    panel.canChooseFiles = NO;
    panel.canChooseDirectories = YES;
    panel.allowsMultipleSelection = NO;
    panel.canCreateDirectories = YES;
    panel.prompt = @"选择";
    if ([panel runModal] != NSModalResponseOK) return NULL;
    return strdup(panel.URL.fileSystemRepresentation);
}

char *jot_choose_export(const char *directory, const char *name, const char *extension) {
    NSSavePanel *panel;
    if (extension[0]) {
        panel = [NSSavePanel savePanel];
        panel.nameFieldStringValue = [NSString stringWithUTF8String:name];
        UTType *type = [UTType typeWithFilenameExtension:[NSString stringWithUTF8String:extension]];
        if (type) panel.allowedContentTypes = @[type];
    } else {
        NSOpenPanel *folder = [NSOpenPanel openPanel];
        folder.canChooseFiles = NO;
        folder.canChooseDirectories = YES;
        folder.allowsMultipleSelection = NO;
        panel = folder;
    }
    panel.canCreateDirectories = YES;
    if (directory[0]) {
        panel.directoryURL = [NSURL fileURLWithPath:[NSString stringWithUTF8String:directory] isDirectory:YES];
    }
    if ([panel runModal] != NSModalResponseOK) return NULL;
    return strdup(panel.URL.fileSystemRepresentation);
}

// AppKit's field editor normally handles Escape by restoring the old text.
// Use the dialog's cancel/create actions for these two text commands.
static char *choose_file(NSArray<UTType *> *types) {
    NSOpenPanel *panel = [NSOpenPanel openPanel];
    panel.allowedContentTypes = types;
    panel.canChooseDirectories = NO;
    if ([panel runModal] != NSModalResponseOK) return NULL;
    return strdup(panel.URL.fileSystemRepresentation);
}

char *jot_choose_markdown(void) {
    return choose_file(@[[UTType typeWithFilenameExtension:@"md"], [UTType typeWithFilenameExtension:@"markdown"], [UTType typeWithFilenameExtension:@"txt"]]);
}

char *jot_choose_docx(void) {
    return choose_file(@[[UTType typeWithFilenameExtension:@"docx"]]);
}

char *jot_choose_css(void) {
    return choose_file(@[[UTType typeWithFilenameExtension:@"css"]]);
}

void jot_file_error(const char *message) {
    NSAlert *alert = [[NSAlert alloc] init];
    alert.messageText = @"无法打开文档";
    alert.informativeText = [NSString stringWithUTF8String:message];
    [alert runModal];
}

char *jot_manage_path(int action, const char *source, const char *target, char **trashed) {
    @autoreleasepool {
        NSFileManager *manager = NSFileManager.defaultManager;
        NSURL *from = [NSURL fileURLWithFileSystemRepresentation:source isDirectory:NO relativeToURL:nil];
        NSURL *to = target ? [NSURL fileURLWithFileSystemRepresentation:target isDirectory:NO relativeToURL:nil] : nil;
        NSError *error = nil;
        BOOL ok;
        if (action == 0) {
            ok = [manager moveItemAtURL:from toURL:to error:&error];
        } else if (action == 1) {
            ok = [manager copyItemAtURL:from toURL:to error:&error];
        } else {
            NSURL *result = nil;
            ok = [manager trashItemAtURL:from resultingItemURL:&result error:&error];
            if (ok) *trashed = strdup(result.fileSystemRepresentation);
        }
        return ok ? NULL : strdup(error.localizedDescription.UTF8String);
    }
}

void jot_reveal_path(const char *path) {
    NSURL *url = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:NO relativeToURL:nil];
    [NSWorkspace.sharedWorkspace activateFileViewerSelectingURLs:@[url]];
}

static NSURL *installedApplication(void) {
    NSURL *bundle = NSBundle.mainBundle.bundleURL;
    return [bundle.pathExtension.lowercaseString isEqualToString:@"app"] ? bundle : nil;
}

char *jot_default_app(const char *uti, bool *own, bool *available) {
    UTType *type = [UTType typeWithIdentifier:@(uti)];
    NSURL *app = installedApplication();
    *available = app && type;
    NSURL *handler = type ? [NSWorkspace.sharedWorkspace URLForApplicationToOpenContentType:type] : nil;
    if (!handler) return NULL;
    *own = [handler.URLByResolvingSymlinksInPath isEqual:app.URLByResolvingSymlinksInPath];
    NSString *name = [NSFileManager.defaultManager displayNameAtPath:handler.path];
    return name ? strdup(name.stringByDeletingPathExtension.UTF8String) : NULL;
}

void jot_set_default_app(const char *uti, void *context, void (*done)(void *, const char *)) {
    UTType *type = [UTType typeWithIdentifier:@(uti)];
    NSURL *app = installedApplication();
    if (!app || !type) {
        done(context, "Open the installed app to change file associations.");
        return;
    }
    [NSWorkspace.sharedWorkspace setDefaultApplicationAtURL:app toOpenContentType:type
        completionHandler:^(NSError *error) {
            done(context, error.localizedDescription.UTF8String);
        }];
}
