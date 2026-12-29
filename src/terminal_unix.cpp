// The terminal's shell on Linux and macOS: a process on a pseudo terminal.
#include "terminal.hpp"
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <cerrno>
#include <csignal>
#include <fcntl.h>
#include <sys/ioctl.h>
#include <termios.h>
#include <unistd.h>
#ifdef Q_OS_LINUX
#include <sys/prctl.h>
#include <sys/syscall.h>
#else
#include <libproc.h>
#include <util.h>
#endif

void Terminal::setup() {
  connect(&shell, &QProcess::started, this, [this] {
    session = shell.processId();
    reader = new QSocketNotifier(fd, QSocketNotifier::Read, this);
    writer = new QSocketNotifier(fd, QSocketNotifier::Write, this);
    writer->setEnabled(false);
    connect(reader, &QSocketNotifier::activated, this, &Terminal::readReady);
    connect(writer, &QSocketNotifier::activated, this, &Terminal::writeReady);
    writeReady();
    monitor.start();
    refresh();
    emit stateChanged();
  });
  connect(&shell, &QProcess::errorOccurred, this,
          [this](QProcess::ProcessError e) {
            if (e == QProcess::FailedToStart)
              finish(shell.errorString());
          });
  connect(&shell, &QProcess::finished, this,
          [this](int code, QProcess::ExitStatus status) {
            if (reader)
              readReady();
            finish(status == QProcess::NormalExit ? tr("Exited (%1)").arg(code)
                                                  : tr("Shell stopped"));
          });
}

void Terminal::shutdown() {
  disconnect(&shell, nullptr, this, nullptr);
  if (shell.state() == QProcess::Starting)
    shell.waitForStarted(300);
  if (running())
    session = shell.processId();
  // A shell may be waiting on a foreground process, or may have suspended
  // and background jobs. Signal only members of this PTY's private session.
  signalJobs(SIGHUP);
  closePty();
  if (running() && !shell.waitForFinished(120)) {
    shell.terminate();
    if (!shell.waitForFinished(120)) {
      shell.kill();
      shell.waitForFinished(500);
    }
  }
  signalJobs(SIGKILL);
}

void Terminal::signalJobs(int sig) {
  if (session <= 1)
    return;
#ifdef Q_OS_MACOS
  std::vector<pid_t> all(size_t(std::max(0, proc_listallpids(nullptr, 0))) + 64);
  const int count = proc_listallpids(all.data(), int(all.size() * sizeof(pid_t)));
  for (int i = 0; i < count; ++i)
    if (all[size_t(i)] > 1 && all[size_t(i)] != session && getsid(all[size_t(i)]) == session)
      ::kill(all[size_t(i)], sig);
#else
  const auto pids = QDir("/proc").entryList(QDir::Dirs | QDir::NoDotAndDotDot,
                                            QDir::Unsorted);
  for (const auto &entry : pids) {
    const int pid = entry.toInt();
    if (pid <= 1 || pid == session || getsid(pid) != session)
      continue;
    // Pin the process before the second session check to avoid signaling an
    // unrelated process if the kernel reuses a PID during shutdown.
    const int handle = int(syscall(SYS_pidfd_open, pid, 0));
    if (handle < 0)
      continue;
    if (getsid(pid) == session)
      syscall(SYS_pidfd_send_signal, handle, sig, nullptr, 0);
    ::close(handle);
  }
#endif
}

void Terminal::closePty() {
  monitor.stop();
  for (auto notifier : {reader, writer})
    if (notifier) {
      notifier->setEnabled(false);
      notifier->deleteLater();
    }
  reader = writer = nullptr;
  if (fd >= 0)
    ::close(fd);
  fd = -1;
  output.clear();
}

void Terminal::endJobs() {
  signalJobs(SIGHUP);
  signalJobs(SIGKILL);
  session = 0;
}

void Terminal::start(const QString &dir) {
  fd = posix_openpt(O_RDWR | O_NOCTTY);
  if (fd >= 0) {
    fcntl(fd, F_SETFD, FD_CLOEXEC);
    fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK);
  }
  if (fd < 0 || grantpt(fd) < 0 || unlockpt(fd) < 0) {
    finish(QString::fromLocal8Bit(strerror(errno)));
    return;
  }
  resizePty();
  auto env = QProcessEnvironment::systemEnvironment();
  QString command = env.value("SHELL");
  if (!QDir::isAbsolutePath(command) || !QFileInfo(command).isExecutable() ||
      !QFileInfo(command).isFile())
    command = QStringLiteral("/bin/sh");
  env.insert("TERM", "xterm-256color");
  env.insert("COLORTERM", "truecolor");
  env.insert("TERM_PROGRAM", "Fyzen Explorer");
  env.insert("PWD", dir);
  env.remove("LINES");
  env.remove("COLUMNS");
  for (const auto *name : {"APPIMAGE", "APPDIR", "ARGV0", "OWD"})
    env.remove(name);
  shell.setProcessEnvironment(env);
  shell.setWorkingDirectory(dir);
  shell.setProcessChannelMode(QProcess::ForwardedChannels);
  shell.setInputChannelMode(QProcess::ForwardedInputChannel);
  shell.setUnixProcessParameters(
      QProcess::UnixProcessFlag::ResetSignalHandlers |
      QProcess::UnixProcessFlag::CloseFileDescriptors);
  // macOS has no way to open it by the other end, only by its name.
  const QByteArray other = ptsname(fd);
  // This runs after fork. Only async-signal-safe operations are allowed
  // here. The working directory is never interpolated into shell input.
  shell.setChildProcessModifier([this, other, master = fd] {
    if (setsid() < 0)
      shell.failChildProcessModifier("setsid", errno);
#ifdef Q_OS_MACOS
    const int slave = ::open(other.constData(), O_RDWR | O_NOCTTY);
#else
    Q_UNUSED(other);
    const int slave = ioctl(master, TIOCGPTPEER, O_RDWR | O_NOCTTY);
#endif
    if (slave < 0 || ioctl(slave, TIOCSCTTY, 0) < 0)
      shell.failChildProcessModifier("terminal", errno);
    for (int target = 0; target <= 2; ++target)
      if (dup2(slave, target) < 0)
        shell.failChildProcessModifier("dup2", errno);
    if (slave > 2)
      ::close(slave);
    if (master > 2)
      ::close(master);
#ifdef Q_OS_LINUX
    prctl(PR_SET_PDEATHSIG, SIGHUP);
#endif
  });
#ifdef Q_OS_MACOS
  // Programs started from the Finder do not have the user's PATH. As in every
  // terminal of macOS, a login shell sets it up.
  shell.start(command, {QStringLiteral("-l"), QStringLiteral("-i")});
#else
  shell.start(command, {QStringLiteral("-i")});
#endif
}

void Terminal::refresh() {
  if (fd < 0 || session <= 1)
    return;
  const pid_t group = tcgetpgrp(fd);
  bool job = group > 0 && group != session;
  // A shell at the prompt can still have background or suspended jobs.
  // Inspect its children without walking the system-wide process table.
#ifdef Q_OS_MACOS
  if (!job) {
    pid_t children[64];
    const int count = proc_listchildpids(pid_t(session), children, sizeof(children));
    for (int i = 0; i < std::min(count, 64) && !job; ++i)
      job = children[i] > 1 && getsid(children[i]) == session;
  }
  proc_vnodepathinfo info{};
  const int known = proc_pidinfo(pid_t(session), PROC_PIDVNODEPATHINFO, 0, &info, sizeof(info));
  QString path = known == int(sizeof(info)) ? QFile::decodeName(info.pvi_cdir.vip_path) : QString();
#else
  if (!job) {
    QFile children(QStringLiteral("/proc/%1/task/%1/children").arg(session));
    if (children.open(QIODevice::ReadOnly)) {
      const auto ids = children.readAll().split(' ');
      for (const auto &id : ids) {
        const auto pid = id.toInt();
        if (pid > 1 && getsid(pid) == session) {
          job = true;
          break;
        }
      }
    }
  }
  QString path =
      QFileInfo(QStringLiteral("/proc/%1/cwd").arg(session)).symLinkTarget();
#endif
  if (path.isEmpty())
    path = cwd;
  if (hasJob != job || cwd != path) {
    hasJob = job;
    cwd = path;
    emit stateChanged();
  }
}

void Terminal::readReady() {
  if (fd < 0)
    return;
  // Return to Qt frequently under sustained output so input remains live.
  char bytes[8192];
  for (int i = 0; i < 16; i++) {
    const auto n = ::read(fd, bytes, sizeof(bytes));
    if (n > 0)
      received(bytes, size_t(n));
    else if (n < 0 && errno == EINTR)
      continue;
    else {
      if ((n == 0 || (errno != EAGAIN && errno != EWOULDBLOCK)) && reader)
        reader->setEnabled(false);
      break;
    }
  }
}
void Terminal::writeReady() {
  if (!writer || fd < 0)
    return;
  while (!output.isEmpty()) {
    const auto n = ::write(fd, output.constData(), size_t(output.size()));
    if (n > 0)
      output.remove(0, n);
    else if (n < 0 && errno == EINTR)
      continue;
    else {
      if (errno != EAGAIN && errno != EWOULDBLOCK)
        output.clear();
      break;
    }
  }
  writer->setEnabled(!output.isEmpty());
}

void Terminal::resizePty() {
  if (fd < 0)
    return;
  winsize ws{};
  ws.ws_row = lines;
  ws.ws_col = cols;
  ioctl(fd, TIOCSWINSZ, &ws);
}
bool Terminal::running() const { return shell.state() != QProcess::NotRunning; }
bool Terminal::open() const { return fd >= 0; }
