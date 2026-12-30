#pragma once
#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDataStream>
#include <QDir>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocalServer>
#include <QLocalSocket>
#include <QQuickWindow>
#include <QTimer>
#ifdef Q_OS_WIN
#include <windows.h>
#endif

// One window per user on macOS and Windows, which have no session bus. A second
// start hands its folders to the first through a local socket.
class Instance : public QObject {
  Q_OBJECT
  QLocalServer server;

  static QString name() {
    // Two users of one computer each have their own.
    const auto user = QDir::homePath().toUtf8() + qgetenv("FYZEN_PROFILE");
    const auto id = QCryptographicHash::hash(user, QCryptographicHash::Sha256);
    return "fyzen-explorer-" + QString::fromLatin1(id.toHex().left(16));
  }
  void show(const QJsonObject &request) {
    if (!window || !controller)
      return;
    QMetaObject::invokeMethod(
        controller, "receive",
        Q_ARG(QVariant, request["paths"].toVariant().toStringList()),
        Q_ARG(QVariant, request["properties"].toBool()), Q_ARG(QVariant, request["reuse"].toBool()),
        Q_ARG(QVariant, request["select"].toBool()));
    if (request["settings"].toBool())
      QMetaObject::invokeMethod(window, "openSettings");
    if (window->visibility() == QWindow::Minimized)
      window->showNormal();
    window->show();
    window->raise();
    window->requestActivate();
  }
  void serve() {
    while (auto *client = server.nextPendingConnection()) {
      connect(client, &QLocalSocket::disconnected, client, &QObject::deleteLater);
      connect(client, &QLocalSocket::readyRead, this, [this, client] {
        if (client->bytesAvailable() > 4 * 1024 * 1024)
          return client->abort();
        if (!client->canReadLine())
          return;
        show(QJsonDocument::fromJson(client->readLine()).object());
        client->write("ok\n");
        client->flush();
        client->disconnectFromServer();
      });
    }
  }

public:
  QQuickWindow *window = nullptr;
  QObject *controller = nullptr;

  bool forwarded(const QStringList &paths, bool, bool selectItems, bool properties,
                 bool settings) {
    QLocalSocket first;
    first.connectToServer(name());
    if (first.waitForConnected(400)) {
#ifdef Q_OS_WIN
      // Only the program the user has just started may bring a window to front.
      AllowSetForegroundWindow(ASFW_ANY);
#endif
      const QJsonObject request{{"paths", QJsonArray::fromStringList(paths)},
                                {"select", selectItems},
                                {"properties", properties},
                                {"settings", settings}};
      first.write(QJsonDocument(request).toJson(QJsonDocument::Compact) + '\n');
      first.flush();
      if (first.waitForReadyRead(5000))
        return true;
    }
    server.setSocketOptions(QLocalServer::UserAccessOption);
    connect(&server, &QLocalServer::newConnection, this, &Instance::serve);
    if (!server.listen(name())) {
      // Left over from one that crashed: nobody answered above.
      QLocalServer::removeServer(name());
      server.listen(name());
    }
    return false;
  }
  // To reuse puts the first folder into the tab that is there.
  void open(const QStringList &paths, bool reuse) {
    show({{"paths", QJsonArray::fromStringList(paths)}, {"reuse", reuse}});
  }
};
#include "instance.hpp.moc"
