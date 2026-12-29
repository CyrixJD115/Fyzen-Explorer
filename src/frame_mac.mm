// The title bar of macOS in the colour of the window below it.
#include <QColor>
#include <QWindow>
#import <AppKit/AppKit.h>

void dressWindow(QWindow *window, const QColor &base, const QColor &, const QColor &) {
  auto *view = reinterpret_cast<NSView *>(window->winId());
  // Without a screen the platform of Qt has no such view.
  if (qEnvironmentVariable("QT_QPA_PLATFORM", "cocoa") != "cocoa" || !view || !view.window)
    return;
  NSWindow *frame = view.window;
  frame.titlebarAppearsTransparent = YES;
  frame.titleVisibility = NSWindowTitleHidden;
  frame.backgroundColor = [NSColor colorWithSRGBRed:base.redF()
                                              green:base.greenF()
                                               blue:base.blueF()
                                              alpha:1];
  frame.appearance = [NSAppearance appearanceNamed:base.lightnessF() < 0.5
                                                       ? NSAppearanceNameDarkAqua
                                                       : NSAppearanceNameAqua];
}
