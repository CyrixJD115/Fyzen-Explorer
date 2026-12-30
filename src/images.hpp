#pragma once
#include <QBuffer>
#include <QCryptographicHash>
#include <QDir>
#include <QIcon>
#include <QImageReader>
#include <QMimeDatabase>
#include <QMutex>
#include <QProcess>
#include <QQuickImageProvider>
#include <QSaveFile>
#include <QSettings>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QUrlQuery>
#include <QAbstractFileIconProvider>
#ifdef Q_OS_WIN
#include <windows.h>
#include <shlobj.h>
#include <shobjidl.h>
#endif

// Use Qt's freedesktop theme lookup (including inherited icons and HiDPI).
// Only this process gets a new search path when a local pack is selected.
class IconThemes {
  QStringList roots;
  QString desktop;

  static bool valid(const QString &path) {
    const QString index = path + "/index.theme";
    if (!QFileInfo(index).isFile())
      return false;
    QSettings pack(index, QSettings::IniFormat);
    // Cursor packs have index.theme too, but no icon directories.
    return pack.contains("Icon Theme/Directories") ||
           pack.contains("Icon Theme/ScaledDirectories");
  }
  bool installed(const QString &name) const {
    if (name.isEmpty() || name.contains('/') || name == "." || name == "..")
      return false;
    for (const auto &root : roots)
      if (valid(root + "/" + name))
        return true;
    return false;
  }

public:
  IconThemes() : roots(QIcon::themeSearchPaths()), desktop(QIcon::themeName()) {
    for (const auto &dir :
         QStandardPaths::standardLocations(QStandardPaths::GenericDataLocation))
      roots.append(dir + "/icons");
    roots.append(QDir::homePath() + "/.icons");
    // Fyzen's own, for systems that have none.
    roots.append(":/icons");
    roots.removeDuplicates();
#ifndef Q_OS_LINUX
    desktop = "fyzen";
    return;
#endif
    // Wayland without a platform theme plugin often reports only hicolor.
    const auto config =
        QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation);
    const auto gtk =
        QSettings(config + "/gtk-3.0/settings.ini", QSettings::IniFormat)
            .value("Settings/gtk-icon-theme-name")
            .toString();
    const auto kde = QSettings(config + "/kdeglobals", QSettings::IniFormat)
                         .value("Icons/Theme")
                         .toString();
    const auto isKde = qEnvironmentVariable("XDG_CURRENT_DESKTOP")
                           .contains("KDE", Qt::CaseInsensitive);
    for (const auto &candidate : {isKde ? kde : gtk, isKde ? gtk : kde}) {
      if (installed(candidate)) {
        desktop = candidate;
        break;
      }
    }
  }
  QStringList available() const {
    QStringList result;
    for (const auto &root : roots) {
      const auto names =
          QDir(root).entryList(QDir::Dirs | QDir::NoDotAndDotDot);
      for (const auto &name : names)
        if (name != "hicolor" && name != "default" && !result.contains(name) &&
            valid(root + "/" + name))
          result.append(name);
    }
    result.sort(Qt::CaseInsensitive);
    return result;
  }
  QString select(const QString &requested) const {
    auto paths = roots;
    auto name = desktop;
    if (QDir::isAbsolutePath(requested)) {
      const QFileInfo dir(QDir::cleanPath(requested));
      if (!valid(dir.absoluteFilePath()))
        return {};
      paths.prepend(dir.absolutePath());
      paths.removeDuplicates();
      name = dir.fileName();
    } else if (!requested.isEmpty()) {
      if (!installed(requested))
        return {};
      name = requested;
    }
    QIcon::setThemeSearchPaths(paths);
    QIcon::setThemeName(name);
    return name;
  }
  QString systemName() const { return desktop; }
};

class Icons : public QQuickImageProvider {
public:
  Icons() : QQuickImageProvider(Pixmap) {}
  QPixmap requestPixmap(const QString &id, QSize *size,
                        const QSize &requested) override {
    const auto name = QUrl::fromPercentEncoding(id.section('?', 0, 0).toUtf8());
    // "file:" and a path: the picture the system gives that file or program.
    auto icon = name.startsWith("file:")
                    ? QAbstractFileIconProvider().icon(QFileInfo(name.mid(5)))
                    : QIcon::fromTheme(name);
    if (icon.isNull())
      icon =
          QIcon::fromTheme(QUrlQuery(id.section('?', 1)).queryItemValue("g"));
    if (icon.isNull())
      icon = QIcon::fromTheme("text-x-generic");
    auto pix = icon.pixmap(std::max(requested.width(), requested.height()) > 0
                               ? requested
                               : QSize(64, 64));
    if (pix.isNull()) {
      pix = QPixmap(1, 1);
      pix.fill(Qt::transparent);
    }
    if (size)
      *size = pix.size();
    return pix;
  }
};

// Qt invokes this provider on its image worker. Rendering never waits for a
// decoder.
class Thumbnails : public QQuickImageProvider {
  QMutex mutex;
  QColor bg, fg;
#ifdef Q_OS_WIN
  // What Explorer shows, or nothing for a kind that only has an icon.
  static QImage ofShell(const QString &path, int side) {
    const auto ready = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    const auto native = QDir::toNativeSeparators(path).toStdWString();
    QImage image;
    IShellItemImageFactory *item = nullptr;
    if (SUCCEEDED(SHCreateItemFromParsingName(native.c_str(), nullptr, IID_PPV_ARGS(&item)))) {
      HBITMAP bitmap = nullptr;
      if (SUCCEEDED(item->GetImage({side, side}, SIIGBF_THUMBNAILONLY, &bitmap))) {
        image = QImage::fromHBITMAP(bitmap);
        DeleteObject(bitmap);
      }
      item->Release();
    }
    if (SUCCEEDED(ready))
      CoUninitialize();
    return image;
  }
#endif
  static QImage generate(const QFileInfo &info, int side) {
    const QString path = info.absoluteFilePath();
    const auto mime = QMimeDatabase().mimeTypeForFile(path).name();
    if (mime.startsWith("image/")) {
      if (info.size() > 80 * 1024 * 1024)
        return {};
      QImageReader reader(path);
      reader.setAutoTransform(true);
      auto original = reader.size();
      if (original.isValid() &&
          std::max(original.width(), original.height()) > side)
        reader.setScaledSize(original.scaled(side, side, Qt::KeepAspectRatio));
      return reader.read();
    }
#ifdef Q_OS_WIN
    return ofShell(path, side);
#endif
    QTemporaryDir dir;
    if (!dir.isValid())
      return {};
    QString output = dir.filePath("frame.png"), scale = QString::number(side);
    auto render = [&](QString tool, QStringList args) {
      QProcess p;
      p.setStandardInputFile(QProcess::nullDevice());
      p.setStandardOutputFile(QProcess::nullDevice());
      p.setStandardErrorFile(QProcess::nullDevice());
      p.start(tool, args);
      if (!p.waitForFinished(15000)) {
        p.kill();
        p.waitForFinished();
        return QImage();
      }
      return p.exitCode() == 0 ? QImage(output) : QImage();
    };
#ifdef Q_OS_MACOS
    // Quick Look knows every kind that has a preview in the Finder.
    output = dir.filePath(info.fileName() + ".png");
    return render("/usr/bin/qlmanage", {"-t", "-s", scale, "-o", dir.path(), path});
#endif
    if (mime == "application/pdf")
      return render("pdftoppm",
                    {"-png", "-singlefile", "-f", "1", "-l", "1", "-scale-to",
                     scale, path, dir.filePath("frame")});
    if (mime.startsWith("video/")) {
      if (!QStandardPaths::findExecutable("ffmpegthumbnailer").isEmpty())
        return render("ffmpegthumbnailer",
                      {"-i", path, "-o", output, "-s", scale, "-c", "png"});
      for (auto start : {"3", "0"}) {
        auto img =
            render("ffmpeg", {"-v", "error", "-nostdin", "-ss", start, "-i",
                              path, "-frames:v", "1", "-vf",
                              "scale=" + scale + ":" + scale +
                                  ":force_original_aspect_ratio=decrease",
                              "-y", output});
        if (!img.isNull())
          return img;
      }
    }
    return {};
  }
  // The icon an application brings along. Never made larger than it is.
  static QImage application(const QFileInfo &info, int side) {
    const auto path = info.filePath().toUtf8();
    const auto bytes = app_icon({path.constData(), size_t(path.size())});
    QBuffer buffer;
    buffer.setData(reinterpret_cast<const char *>(bytes.data()), qsizetype(bytes.size()));
    buffer.open(QIODevice::ReadOnly);
    QImageReader reader(&buffer);
    const auto full = reader.size();
    const bool drawing = reader.format().startsWith("svg");
    if (full.isValid() && (drawing || full.width() > side || full.height() > side))
      reader.setScaledSize(full.scaled(side, side, Qt::KeepAspectRatio));
    return bytes.empty() ? QImage() : reader.read();
  }
  static void tint(QImage &img, QColor base, QColor accent) {
    img = img.convertToFormat(QImage::Format_ARGB32);
    for (int y = 0; y < img.height(); ++y) {
      auto line = reinterpret_cast<QRgb *>(img.scanLine(y));
      for (int x = 0; x < img.width(); ++x) {
        auto rgb = line[x];
        float lum = (qRed(rgb) * 0.2126f + qGreen(rgb) * 0.7152f +
                     qBlue(rgb) * 0.0722f) /
                    255.f;
        auto mix = [lum](int a, int b) { return int(a + (b - a) * lum); };
        line[x] = qRgba(mix(base.red(), accent.red()),
                        mix(base.green(), accent.green()),
                        mix(base.blue(), accent.blue()), qAlpha(rgb));
      }
    }
  }

public:
  Thumbnails() : QQuickImageProvider(Image, ForceAsynchronousImageLoading) {}
  std::function<void(QString)> failed;
  void colors(QColor base, QColor accent) {
    QMutexLocker lock(&mutex);
    bg = base;
    fg = accent;
  }
  QImage requestImage(const QString &id, QSize *size,
                      const QSize &req) override {
    const auto path = QUrl::fromPercentEncoding(id.section('?', 0, 0).toUtf8());
    const QUrlQuery query(id.section('?', 1));
    const bool mono = query.queryItemValue("tom") == "mono";
    const bool app = query.hasQueryItem("app");
    QColor base, accent;
    {
      QMutexLocker lock(&mutex);
      base = bg;
      accent = fg;
    }
    int want = std::max(req.width(), req.height());
    const int side = want > 256 ? 512 : want > 0 && want <= 128 ? 128 : 256;
    QFileInfo info(path);
    QImage img;
    if (info.isFile() && info.isAbsolute()) {
      auto key = path.toUtf8() + '\0' +
                 QByteArray::number(info.lastModified().toMSecsSinceEpoch()) +
                 ':' + QByteArray::number(info.size()) + ':' +
                 QByteArray::number(side);
      if (app)
        key += ":app";
      if (mono)
        key += (base.name() + accent.name()).toUtf8();
      const QString name = QString::fromLatin1(
          QCryptographicHash::hash(key, QCryptographicHash::Sha256).toHex());
      QDir cache(
          QStandardPaths::writableLocation(QStandardPaths::CacheLocation) +
          "/thumbnails");
      const auto file = cache.filePath(name + ".png");
      if (!img.load(file)) {
        img = app ? application(info, side) : generate(info, side);
        if (!img.isNull()) {
          if (mono)
            tint(img, base, accent);
          cache.mkpath(".");
          QSaveFile out(file);
          if (out.open(QIODevice::WriteOnly) && img.save(&out, "PNG"))
            out.commit();
        }
      }
    }
    if (img.isNull()) {
      if (failed && !app)
        failed(path);
      img = QImage(1, 1, QImage::Format_ARGB32);
      img.fill(Qt::transparent);
    }
    if (size)
      *size = img.size();
    return img;
  }
};
