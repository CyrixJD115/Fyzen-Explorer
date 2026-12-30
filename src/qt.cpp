#include <QtGlobal>
#ifdef Q_OS_LINUX
#include "bus.hpp"
#include "portal.hpp"
#else
#include "instance.hpp"
#endif
#include "fyzen-explorer/src/qt.rs.h"
#include "images.hpp"
#include "model.hpp"
#include "terminal.hpp"
#ifdef FYZEN_WINDOWSYSTEM
#include <KWindowSystem>
#endif
#include <QClipboard>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileSystemWatcher>
#include <QElapsedTimer>
#include <QFileInfo>
#include <QFileOpenEvent>
#include <QFontDatabase>
#include <QGuiApplication>
#include <QJsonObject>
#include <QMimeData>
#include <QQmlApplicationEngine>
#include <QQmlComponent>
#include <QQmlContext>
#include <QThread>
#include <QThreadPool>
#include <QTimer>
#include <QUuid>

#ifdef Q_OS_WIN
#include <dwmapi.h>
#endif

// The title bar in the colours of the theme. Elsewhere the desktop draws it.
#ifdef Q_OS_MACOS
void dressWindow(QWindow *window, const QColor &base, const QColor &text, const QColor &edge);
#else
static void dressWindow(QWindow *window, const QColor &base, const QColor &text, const QColor &edge) {
#ifdef Q_OS_WIN
  if (QGuiApplication::platformName() != "windows")
    return;
  const auto handle = reinterpret_cast<HWND>(window->winId());
  // By number: older headers do not name them, and older systems ignore them.
  constexpr DWORD darkMode = 20, borderColor = 34, captionColor = 35, textColor = 36;
  const BOOL dark = base.lightnessF() < 0.5;
  DwmSetWindowAttribute(handle, darkMode, &dark, sizeof(dark));
  for (auto [what, color] : {std::pair(captionColor, base), {textColor, text}, {borderColor, edge}}) {
    const COLORREF value = RGB(color.red(), color.green(), color.blue());
    DwmSetWindowAttribute(handle, what, &value, sizeof(value));
  }
#else
  Q_UNUSED(window) Q_UNUSED(base) Q_UNUSED(text) Q_UNUSED(edge)
#endif
}
#endif

static QString from(rust::Str s) {
  return QString::fromUtf8(s.data(), s.size());
}
static rust::Str view(const QByteArray &a) {
  return {a.constData(), size_t(a.size())};
}

rust::Vec<rust::String> mime_info(rust::Str input) {
  auto path = from(input);
  thread_local QMimeDatabase db;
  QFileInfo file(path);
  auto mime = file.isDir() ? db.mimeTypeForName("inode/directory")
              : file.isSymLink() && !file.exists()
                  ? db.mimeTypeForName("inode/symlink")
                  : db.mimeTypeForFile(path, QMimeDatabase::MatchExtension);
  if (mime.isDefault() && file.isFile() && file.size() > 0)
    mime = db.mimeTypeForFile(path);
  rust::Vec<rust::String> info;
  for (auto s :
       {mime.name(), mime.comment(), mime.iconName(), mime.genericIconName()})
    info.push_back(s.toStdString());
  return info;
}
rust::Vec<int32_t> dimensions(rust::Str input) {
  auto size = QImageReader(from(input)).size();
  return {size.width(), size.height()};
}

static thread_local std::atomic_bool *stop = nullptr;
static thread_local std::function<void(QVariant)> report;
bool is_cancelled() { return stop && stop->load(); }
void send_partial(rust::Str result) {
  if (report && !is_cancelled())
    report(QJsonDocument::fromJson(QByteArray(result.data(), result.size()))
               .toVariant());
}

static QJsonArray invoke(const QByteArray &method, const QByteArray &args) {
  auto result = dispatch(view(method), view(args));
  return QJsonDocument::fromJson(
             QByteArray::fromRawData(result.data(), result.size()))
      .array();
}
static QByteArray serialize(const QVariantList &args) {
  return QJsonDocument(QJsonArray::fromVariantList(args))
      .toJson(QJsonDocument::Compact);
}

class Native : public QObject {
  Q_OBJECT
  Q_PROPERTY(QVariantMap clipboard READ clipboard NOTIFY clipboardChanged)
  QFileSystemWatcher watcher;
  QHash<QString, int> watches;
  QThreadPool workers;
  int counter = 0;
  QHash<int, std::shared_ptr<std::atomic_bool>> jobs;
  IconThemes icons;
#ifdef Q_OS_WIN
  static inline const QString dropEffect =
      R"(application/x-qt-windows-mime;value="Preferred DropEffect")";
#endif

public:
  Thumbnails *thumbs = nullptr;
  Native() {
    workers.setMaxThreadCount(std::clamp(QThread::idealThreadCount(), 3, 8));
    connect(QGuiApplication::clipboard(), &QClipboard::dataChanged, this,
            &Native::clipboardChanged);
    connect(&watcher, &QFileSystemWatcher::directoryChanged, this,
            &Native::changed);
    connect(&watcher, &QFileSystemWatcher::fileChanged, this,
            [this](const QString &path) {
              // Atomic replacement can drop the watch, even for identical data.
              if (watches.contains(path) && QFileInfo::exists(path) &&
                  !watcher.files().contains(path))
                watcher.addPath(path);
              emit changed(path);
            });
  }
  ~Native() {
    for (auto &job : std::as_const(jobs))
      *job = true;
    workers.clear();
    workers.waitForDone();
  }
  Q_INVOKABLE QVariant call(const QString &method, const QVariantList &args) {
    auto result = invoke(method.toUtf8(), serialize(args));
    if (result.size() > 1)
      emit error(result.at(1).toString());
    return result.at(0).toVariant();
  }
  Q_INVOKABLE int run(const QString &method, const QVariantList &args) {
    int id = ++counter;
    auto flag = std::make_shared<std::atomic_bool>(false);
    jobs.insert(id, flag);
    workers.start([this, id, flag, m = method.toUtf8(), a = serialize(args)]() {
      stop = flag.get();
      report = [this, id, flag](QVariant value) {
        QMetaObject::invokeMethod(
            this,
            [this, id, flag, value] {
              if (!*flag)
                emit partial(id, value);
            },
            Qt::QueuedConnection);
      };
      auto result = *flag ? QJsonArray() : invoke(m, a);
      report = {};
      stop = nullptr;
      QMetaObject::invokeMethod(
          this,
          [this, id, result, flag] {
            jobs.remove(id);
            const auto value = result.at(0).toVariant();
            const auto problem = result.at(1).toString();
            *flag ? emit stopped(id, value, problem) : emit finished(id, value, problem);
          },
          Qt::QueuedConnection);
    });
    return id;
  }
  Q_INVOKABLE void cancel(int id) {
    if (auto flag = jobs.value(id))
      *flag = true;
  }
  Q_INVOKABLE void watch(const QString &path) {
    if (!path.isEmpty() && ++watches[path] == 1)
      watcher.addPath(path);
  }
  Q_INVOKABLE void unwatch(const QString &path) {
    auto i = watches.find(path);
    if (i != watches.end() && --i.value() <= 0) {
      watches.erase(i);
      watcher.removePath(path);
    }
  }
  Q_INVOKABLE void colors(QColor base, QColor accent) {
    thumbs->colors(base, accent);
  }
  Q_INVOKABLE void frame(QQuickWindow *window, QColor base, QColor text, QColor edge) {
    if (window)
      dressWindow(window, base, text, edge);
  }
  Q_INVOKABLE QStringList iconThemes() const { return icons.available(); }
  Q_INVOKABLE QString systemIcons() const { return icons.systemName(); }
  Q_INVOKABLE QString useIcons(const QString &name) const {
    return icons.select(name);
  }
  Q_INVOKABLE bool hasIcon(const QString &name) const {
    return QIcon::hasThemeIcon(name);
  }
  Q_INVOKABLE QString iconFile(const QString &path) const {
    const QFileInfo file(path);
    if (!file.isAbsolute() || !file.isFile() || file.size() > 16 * 1024 * 1024)
      return {};
    return QUrl::fromLocalFile(path).toString(QUrl::FullyEncoded);
  }
  Q_INVOKABLE QString token() {
    return QUuid::createUuid().toString(QUuid::Id128);
  }
  Q_INVOKABLE QVariantMap modifiers() {
    auto keys = QGuiApplication::queryKeyboardModifiers();
    return {{"ctrl", keys.testFlag(Qt::ControlModifier)},
            {"shift", keys.testFlag(Qt::ShiftModifier)},
            {"alt", keys.testFlag(Qt::AltModifier)}};
  }
  Q_INVOKABLE QString uri(const QString &path) {
    return QUrl::fromLocalFile(path).toString(QUrl::FullyEncoded);
  }
  Q_INVOKABLE QString local(const QString &url) {
    if (QDir::isAbsolutePath(url))
      return QDir::fromNativeSeparators(url);
    return localPath(QUrl(url));
  }
  // Another computer in the address of a file is a share on Windows. Elsewhere
  // it means nothing that could be opened.
  static QString localPath(const QUrl &url) {
#ifndef Q_OS_WIN
    if (!url.host().isEmpty())
      return {};
#endif
    return url.isLocalFile() ? url.toLocalFile() : QString();
  }
  Q_INVOKABLE void copy(const QStringList &paths, const QString &mode) {
    auto clipboard = QGuiApplication::clipboard();
    if (mode == "clear") {
      clipboard->clear();
      return;
    }
    // Other programs of Windows expect its own way to write a path.
    QStringList shown;
    for (const auto &path : paths)
      shown << (QDir::isAbsolutePath(path) ? QDir::toNativeSeparators(path) : path);
    if (mode == "text") {
      clipboard->setText(shown.join('\n'));
      return;
    }
    if (paths.isEmpty())
      return;
    auto data = new QMimeData;
    QList<QUrl> urls;
    QByteArray gnome = mode == "cut" ? "cut" : "copy";
    for (const auto &path : paths) {
      urls << QUrl::fromLocalFile(path);
      gnome += '\n' + urls.last().toEncoded();
    }
    data->setUrls(urls);
    data->setText(shown.join('\n'));
#ifdef Q_OS_WIN
    // DROPEFFECT_MOVE is 2, and a copy that may also be linked is 5.
    data->setData(dropEffect, QByteArray::fromHex(mode == "cut" ? "02000000" : "05000000"));
#endif
    data->setData("application/x-kde-cutselection", mode == "cut" ? "1" : "0");
    data->setData("x-special/gnome-copied-files", gnome);
    clipboard->setMimeData(data);
  }
  QVariantMap clipboard() const {
    const auto *data = QGuiApplication::clipboard()->mimeData();
    bool cut = false;
    QStringList paths;
    if (data) {
      for (auto url : data->urls())
        if (const auto path = localPath(url); !path.isEmpty())
          paths << path;
      cut = data->data("application/x-kde-cutselection").trimmed() == "1";
      if (data->hasFormat("x-special/gnome-copied-files")) {
        auto lines = data->data("x-special/gnome-copied-files").split('\n');
        cut = lines.takeFirst().trimmed() == "cut";
        if (paths.isEmpty())
          for (auto line : lines) {
            auto url = QUrl::fromEncoded(line.trimmed());
            if (const auto path = localPath(url); !path.isEmpty())
              paths << path;
          }
      }
#ifdef Q_OS_WIN
      const auto effect = data->data(dropEffect);
      if (!effect.isEmpty())
        cut = (effect.at(0) & 2) && !(effect.at(0) & 1);
#endif
    }
    return {{"modo", paths.isEmpty() ? ""
                     : cut           ? "recortar"
                                     : "copiar"},
            {"quantidade", int(paths.size())},
            {"caminhos", paths}};
  }
signals:
  void error(QString message);
  void clipboardChanged();
  void changed(QString path);
  void failedThumbnail(QString path);
  void finished(int token, QVariant result, QString error);
  // One that was cancelled has come to its end. Most callers do not care.
  void stopped(int id, const QVariant &result, const QString &error);
  void partial(int token, QVariant result);
};
#include "qt.cpp.moc"

// Decide before creating the window. A new process (--no-dbus) can still be
// on Hyprland, and a Den theme can be present on another desktop.
static bool hyprlandWindow() {
#ifndef Q_OS_LINUX
  return false;
#else
  const auto platform = QGuiApplication::platformName();
  if (!platform.startsWith("wayland") && platform != "xcb")
    return false;

  // A nested Wayland session can inherit the outer desktop's environment.
  const auto signature = qEnvironmentVariable("HYPRLAND_INSTANCE_SIGNATURE");
  const auto runtime = qEnvironmentVariable("XDG_RUNTIME_DIR");
  const auto display = qEnvironmentVariable("WAYLAND_DISPLAY");
  if (!signature.isEmpty() && !runtime.isEmpty() && !display.isEmpty()) {
    QFile lock(runtime + "/hypr/" + signature + "/hyprland.lock");
    if (lock.open(QIODevice::ReadOnly)) {
      lock.readLine(64); // PID
      const auto socket = QString::fromUtf8(lock.readLine(256).trimmed());
      if (!socket.isEmpty())
        return QDir(runtime).absoluteFilePath(display) ==
               QDir(runtime).absoluteFilePath(socket);
    }
  }
  const auto desktop = qEnvironmentVariable(
      "XDG_CURRENT_DESKTOP", qEnvironmentVariable("XDG_SESSION_DESKTOP"));
  return desktop.split(':').contains("Hyprland", Qt::CaseInsensitive);
#endif
}

#ifdef Q_OS_LINUX
#include <dlfcn.h>
#include <unistd.h>
// Releases bring libraries along that some systems lack. That of the system
// comes first, since it fits the rest of the system. What is loaded here is
// found under its name when a plugin asks for it.
static void loadMissing() {
  QDir folder(QFileInfo(QFile::symLinkTarget("/proc/self/exe")).path() + "/lib/fallback");
  // This one knows the insides of libxkbcommon, which is loaded by now, and only
  // gets along with its twin. Where X11 lacks it, start over with both of ours.
  const char *pair = "libxkbcommon-x11.so.0", *mark = "FYZEN_XKB";
  const auto twin = QFile::encodeName(folder.filePath("xkb/libxkbcommon.so.0"));
  const bool ours = qEnvironmentVariableIsSet(mark);
  if (ours) {
    // What Fyzen starts shall not have it.
    const auto before = qgetenv(mark);
    before.isEmpty() ? qunsetenv("LD_PRELOAD") : qputenv("LD_PRELOAD", before);
    qunsetenv(mark);
  } else if (QFile::exists(QFile::decodeName(twin)) && !dlopen(pair, RTLD_LAZY)) {
    const auto platform = qgetenv("QT_QPA_PLATFORM");
    if (platform.isEmpty() ? qEnvironmentVariableIsEmpty("WAYLAND_DISPLAY") : platform.startsWith("xcb")) {
      const auto before = qgetenv("LD_PRELOAD");
      qputenv(mark, before);
      qputenv("LD_PRELOAD", before.isEmpty() ? twin : twin + ':' + before);
      QFile line("/proc/self/cmdline");
      if (line.open(QIODevice::ReadOnly)) {
        auto words = line.readAll().split('\0');
        words.removeLast(); // each ends with a zero
        std::vector<char *> argv;
        for (auto &word : words)
          argv.push_back(word.data());
        argv.push_back(nullptr);
        execv("/proc/self/exe", argv.data());
      }
      qputenv("LD_PRELOAD", before);
      qunsetenv(mark);
    }
  }
  for (const auto &name : folder.entryList({"*.so*"}, QDir::Files))
    if ((ours || name != pair) && !dlopen(name.toLocal8Bit().constData(), RTLD_LAZY | RTLD_GLOBAL))
      dlopen(QFile::encodeName(folder.filePath(name)).constData(), RTLD_LAZY | RTLD_GLOBAL);
}
#endif

#ifdef Q_OS_LINUX
// On X11, Qt 6.12 may take a close event from its queue while it draws a frame,
// and goes on with the window that is gone by then. So close it right after.
class LateClose : public QObject {
  bool now = false;
  bool eventFilter(QObject *target, QEvent *event) override {
    auto *window = qobject_cast<QWindow *>(target);
    if (event->type() != QEvent::Close || now || !window)
      return QObject::eventFilter(target, event);
    event->ignore();
    QTimer::singleShot(0, window, [this, window] {
      now = true;
      window->close();
      now = false;
    });
    return true;
  }
};
#endif

#ifdef Q_OS_MACOS
// The Finder does not start a program again to open more with it. It sends an
// event, and the first can come before there is a window.
class OpenedFiles : public QObject {
  bool eventFilter(QObject *target, QEvent *event) override {
    if (event->type() != QEvent::FileOpen)
      return QObject::eventFilter(target, event);
    // Folders come with a slash at their end.
    const auto path = QDir::cleanPath(static_cast<QFileOpenEvent *>(event)->file());
    // What was named on the command line comes as an event once more.
    const bool known = age.elapsed() < 10000 && given.removeOne(QFileInfo(path).canonicalFilePath());
    if (!path.isEmpty() && !known) {
      waiting << path;
      deliver();
    }
    return true;
  }

public:
  QStringList waiting, given;
  QElapsedTimer age;
  bool fresh = true; // nothing was asked for yet
  Instance *instance = nullptr;
  void deliver() {
    if (!instance || waiting.isEmpty())
      return;
    // Started by opening a folder, Fyzen shows that instead of its first tab.
    instance->open(waiting, fresh && age.elapsed() < 10000);
    fresh = false;
    waiting.clear();
  }
};
#endif

// Each request gets its own model, QML singletons and watchers. Keep the
// image providers alive until the request's window has been destroyed.
class WindowContext : public QObject {
  Native native;
  QQmlApplicationEngine engine;

public:
  QObject *controller = nullptr;
  explicit WindowContext(QObject *parent = nullptr) : QObject(parent) {}
#ifndef Q_OS_LINUX
  using ChooserRequest = QObject;
#endif
  QQuickWindow *load(const QVariantMap &options, ChooserRequest *request = nullptr) {
    native.thumbs = new Thumbnails;
    native.thumbs->failed = [this](QString path) { emit native.failedThumbnail(path); };
    engine.addImageProvider("miniatura", native.thumbs);
    engine.addImageProvider("icone", new Icons);
    auto ctx = engine.rootContext();
    ctx->setContextProperty("Native", &native);
    ctx->setContextProperty("opcoes", options);
    if (request) {
      ctx->setContextProperty("chooser", request);
#ifdef Q_OS_LINUX
      ctx->setContextProperty("pickerOptions", request->options());
#endif
    }
    const QString prefix = "qrc:/qml/views/";
    QQmlComponent backend(&engine, QUrl(prefix + "App.qml"));
    controller = backend.create();
    if (!controller) {
      qCritical() << backend.errors();
      return nullptr;
    }
    controller->setParent(&engine);
    ctx->setContextProperty("arquivos", controller);
    engine.load(QUrl(prefix + (request ? "Picker.qml"
                                       : options.contains("setup") ? "Setup.qml" : "Main.qml")));
    if (engine.rootObjects().isEmpty())
      return nullptr;
    return qobject_cast<QQuickWindow *>(engine.rootObjects().first());
  }
};

int launch(rust::Str input) {
  int argc = 1;
  char name[] = "fyzen-explorer";
  char *argv[] = {name, nullptr};
  auto options = QJsonDocument::fromJson(QByteArray(input.data(), input.size()))
                     .object()
                     .toVariantMap();
#ifdef Q_OS_LINUX
  if (options["hyprlandService"].toBool()) {
    QCoreApplication service(argc, argv);
    return hyprlandService(service);
  }
#endif
  QLocale::setDefault(QLocale(QLocale::English, QLocale::UnitedStates));
#ifdef Q_OS_LINUX
  loadMissing();
#endif
  QGuiApplication app(argc, argv);
#ifdef Q_OS_MACOS
  OpenedFiles opened;
  opened.age.start();
  for (const auto &path : options["paths"].toStringList())
    opened.given << QFileInfo(path).canonicalFilePath();
  opened.fresh = opened.given.isEmpty();
  app.installEventFilter(&opened);
#endif
  options["hyprland"] = hyprlandWindow();
  QGuiApplication::setApplicationName(name);
  QGuiApplication::setApplicationDisplayName("Fyzen Explorer");
  const bool portal = options["portal"].toBool();
  QGuiApplication::setDesktopFileName(portal ? "org.furarchy.FyzenExplorer.Picker"
                                              : "org.furarchy.FyzenExplorer");
  Q_INIT_RESOURCE(assets);
  Q_INIT_RESOURCE(fyzen);
  Instance instance;
  if (!portal && !options["standalone"].toBool() &&
      instance.forwarded(options["paths"].toStringList(),
                         options["service"].toBool(), options["select"].toBool(),
                         options["properties"].toBool(), options["settings"].toBool()))
    return 0;
  for (auto f : QDir(":/assets/fonts").entryList({"*.ttf"}, QDir::Files))
    QFontDatabase::addApplicationFont(":/assets/fonts/" + f);
  QIcon::setFallbackThemeName("breeze-dark");
  if (QIcon::themeName().isEmpty() || QIcon::themeName() == "hicolor" ||
      app.platformName() == "offscreen" || app.platformName() == "minimal") {
    for (auto theme : {"CyberKDE", "breeze-dark", "breeze", "Adwaita", "fyzen"}) {
      bool found = false;
      for (auto dir : QIcon::themeSearchPaths())
        if (QFile::exists(dir + "/" + theme + "/index.theme")) {
          found = true;
          break;
        }
      if (found) {
        QIcon::setThemeName(theme);
        break;
      }
    }
  }
  app.setWindowIcon(QIcon(":/assets/org.furarchy.FyzenExplorer.svg"));
  qmlRegisterType<FileModel>("Fyzen.Explorer", 1, 0, "FileModel");
  qmlRegisterType<Terminal>("Fyzen.Explorer", 1, 0, "Terminal");
#ifdef Q_OS_LINUX
  if (portal) {
    app.setQuitOnLastWindowClosed(false);
    return runPortal(app, [options](ChooserRequest *request) {
      auto ui = new WindowContext(request);
      auto window = ui->load(options, request);
      if (!window) {
        request->cancel();
        return;
      }
      QObject::connect(request, &ChooserRequest::finished, window, &QWindow::hide);
#ifdef FYZEN_WINDOWSYSTEM
      const auto parent = request->options().value("parentWindow").toString();
      if (parent.startsWith("wayland:") && KWindowSystem::isPlatformWayland())
        KWindowSystem::setMainWindow(window, parent.mid(8));
      else if (parent.startsWith("x11:") && KWindowSystem::isPlatformX11())
        KWindowSystem::setMainWindow(window, WId(parent.mid(4).toULongLong(nullptr, 16)));
#endif
      window->show();
      window->requestActivate();
    });
  }
#endif
  WindowContext ui;
  auto window = ui.load(options);
  if (!window)
    return 1;
  instance.controller = ui.controller;
  instance.window = window;
#ifdef Q_OS_LINUX
  LateClose late;
  if (QGuiApplication::platformName() == "xcb")
    window->installEventFilter(&late);
#endif
#ifdef Q_OS_MACOS
  opened.instance = &instance;
  QTimer::singleShot(0, &opened, &OpenedFiles::deliver);
#endif
  auto script = options["script"].toString();
  if (!script.isEmpty())
    QTimer::singleShot(1200, window, [window, script] {
      window->setProperty("roteiroJs", script);
    });
  auto capture = options["capture"].toString();
  if (!capture.isEmpty())
    QTimer::singleShot(options["wait"].toInt(), window, [window, capture] {
      auto image = window->grabWindow();
      if (!image.save(capture, "PNG")) {
        qCritical() << "Could not save" << capture;
        QCoreApplication::exit(1);
      } else
        QCoreApplication::quit();
    });
  return app.exec();
}
