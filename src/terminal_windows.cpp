// The terminal's shell on Windows: a process on a pseudo console.
#include "terminal.hpp"
#include <QDir>
#include <QFileInfo>
#include <QStandardPaths>
#include <QUrl>
#include <condition_variable>
#include <mutex>
#include <thread>
#include <windows.h>
#include <tlhelp32.h>

namespace {
// Not every toolchain declares these, so ask the system for them.
using Create = HRESULT(WINAPI *)(COORD, HANDLE, HANDLE, DWORD, void **);
using Resize = HRESULT(WINAPI *)(void *, COORD);
using Close = void(WINAPI *)(void *);
template <class F> F of(const char *name) {
  static const auto kernel = GetModuleHandleW(L"kernel32.dll");
  return reinterpret_cast<F>(reinterpret_cast<void *>(GetProcAddress(kernel, name)));
}
QString problem() { return qt_error_string(int(GetLastError())); }

// PowerShell keeps the folder it is in to itself. Its prompt can tell, in the
// way that Windows Terminal reads too.
const wchar_t prompt[] =
    LR"($global:__fyzen = $function:prompt; function global:prompt { $p = $executionContext.SessionState.Path.CurrentLocation; $s = & $global:__fyzen; if ($p.Provider.Name -eq 'FileSystem') { "$([char]27)]9;9;$($p.ProviderPath)$([char]7)$s" } else { $s } })";
} // namespace

struct Terminal::Console {
  void *pty = nullptr;
  HANDLE input = nullptr, output = nullptr;
  HANDLE process = nullptr;
  DWORD id = 0;
  bool tells = false;
  std::thread reading, writing, waiting;
  std::mutex lock;
  std::condition_variable wake;
  QByteArray queue;
  bool closing = false;

  // Closing the console ends what runs in it. It waits until its last words
  // are read, which the reading thread does.
  void end() {
    {
      std::lock_guard hold(lock);
      if (closing)
        return;
      closing = true;
      queue.clear();
    }
    wake.notify_all();
    if (pty)
      of<Close>("ClosePseudoConsole")(pty);
    pty = nullptr;
    if (process && WaitForSingleObject(process, 400) == WAIT_TIMEOUT)
      TerminateProcess(process, 1);
    for (auto *t : {&writing, &reading, &waiting})
      if (t->joinable())
        t->join();
    for (auto *h : {&input, &output, &process}) {
      if (*h)
        CloseHandle(*h);
      *h = nullptr;
    }
  }
  ~Console() { end(); }
};

void Terminal::setup() {
  // The folder, from the prompt above or a shell that is set up to tell.
  static const VTermStateFallbacks others = [] {
    VTermStateFallbacks f{};
    f.osc = [](int command, VTermStringFragment part, void *user) {
      auto *t = static_cast<Terminal *>(user);
      if (command != 9 && command != 7)
        return 0;
      if (part.initial)
        t->folderNote.clear();
      if (t->folderNote.size() < 4096)
        t->folderNote.append(part.str, qsizetype(part.len));
      if (!part.final)
        return 1;
      QString path = QString::fromUtf8(t->folderNote);
      if (command == 7)
        path = QUrl(path).toLocalFile();
      else if (path.startsWith("9;"))
        path = path.mid(2).remove('"');
      else
        return 0;
      path = QDir::fromNativeSeparators(path);
      if (QDir::isAbsolutePath(path) && path != t->cwd) {
        t->cwd = path;
        emit t->stateChanged();
      }
      return 1;
    };
    return f;
  }();
  fallbacks = &others;
  vterm_screen_set_unrecognised_fallbacks(screen, fallbacks, this);
}
// They end with their console.
void Terminal::endJobs() {}
void Terminal::shutdown() { closePty(); }
bool Terminal::running() const { return bool(console); }
bool Terminal::open() const { return bool(console); }

void Terminal::closePty() {
  monitor.stop();
  output.clear();
  // Keep it alive until its threads are done with it.
  if (const auto old = std::exchange(console, nullptr))
    old->end();
}

void Terminal::start(const QString &dir) {
  const auto create = of<Create>("CreatePseudoConsole");
  if (!create) {
    finish(tr("The terminal needs Windows 10 version 1809 or newer"));
    return;
  }
  auto c = std::make_shared<Console>();
  HANDLE childInput = nullptr, childOutput = nullptr;
  if (!CreatePipe(&childInput, &c->input, nullptr, 0) ||
      !CreatePipe(&c->output, &childOutput, nullptr, 0)) {
    finish(problem());
    return;
  }
  const auto made = create({SHORT(cols), SHORT(lines)}, childInput, childOutput, 0, &c->pty);
  CloseHandle(childInput);
  CloseHandle(childOutput);
  if (FAILED(made)) {
    finish(qt_error_string(int(made)));
    return;
  }

  // PowerShell 7 where it is installed, then the one that always is.
  QString shell;
  for (const auto *name : {"pwsh", "powershell", "cmd"})
    if (shell.isEmpty())
      shell = QStandardPaths::findExecutable(name);
  if (shell.isEmpty())
    shell = qEnvironmentVariable("COMSPEC", "cmd.exe");
  const auto chosen = qEnvironmentVariable("FYZEN_SHELL");
  if (QFileInfo(chosen).isFile())
    shell = chosen;
  c->tells = shell.contains("powershell", Qt::CaseInsensitive) ||
             shell.contains("pwsh", Qt::CaseInsensitive);
  std::wstring command = L"\"" + QDir::toNativeSeparators(shell).toStdWString() + L"\"";
  if (c->tells)
    command += L" -NoLogo -NoExit -Command \"" +
               QString::fromWCharArray(prompt).replace('"', "\\\"").toStdWString() + L"\"";

  SIZE_T size = 0;
  InitializeProcThreadAttributeList(nullptr, 1, 0, &size);
  std::vector<char> list(size);
  STARTUPINFOEXW info{};
  info.StartupInfo.cb = sizeof(info);
  // Without this, a program started with its output sent elsewhere would send
  // that of the shell there as well.
  info.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
  info.lpAttributeList = reinterpret_cast<LPPROC_THREAD_ATTRIBUTE_LIST>(list.data());
  constexpr DWORD_PTR pseudoConsole = 0x00020016;
  PROCESS_INFORMATION process{};
  const auto folder = QDir::toNativeSeparators(dir).toStdWString();
  SetEnvironmentVariableW(L"TERM_PROGRAM", L"Fyzen Explorer");
  SetEnvironmentVariableW(L"COLORTERM", L"truecolor");
  const bool started =
      InitializeProcThreadAttributeList(info.lpAttributeList, 1, 0, &size) &&
      UpdateProcThreadAttribute(info.lpAttributeList, 0, pseudoConsole, c->pty,
                                sizeof(c->pty), nullptr, nullptr) &&
      CreateProcessW(nullptr, command.data(), nullptr, nullptr, FALSE,
                     EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT, nullptr,
                     folder.c_str(), &info.StartupInfo, &process);
  const auto why = started ? QString() : problem();
  DeleteProcThreadAttributeList(info.lpAttributeList);
  if (!started) {
    finish(why);
    return;
  }
  CloseHandle(process.hThread);
  c->process = process.hProcess;
  c->id = process.dwProcessId;
  console = c;

  // The threads only know the console, and find out here whether this terminal
  // still shows it.
  auto *raw = c.get();
  c->reading = std::thread([raw, this] {
    char bytes[16384];
    DWORD n = 0;
    while (ReadFile(raw->output, bytes, sizeof(bytes), &n, nullptr) && n) {
      {
        std::lock_guard hold(raw->lock);
        if (raw->closing)
          continue;
      }
      // The terminal waits for this thread before it goes.
      QMetaObject::invokeMethod(
          this,
          [this, raw, data = QByteArray(bytes, int(n))] {
            if (console.get() == raw)
              received(data.constData(), size_t(data.size()));
          },
          Qt::QueuedConnection);
    }
  });
  c->writing = std::thread([raw] {
    for (;;) {
      QByteArray data;
      {
        std::unique_lock hold(raw->lock);
        raw->wake.wait(hold, [raw] { return raw->closing || !raw->queue.isEmpty(); });
        if (raw->closing)
          return;
        data = std::exchange(raw->queue, {});
      }
      const char *at = data.constData();
      auto left = DWORD(data.size());
      DWORD n = 0;
      while (left && WriteFile(raw->input, at, left, &n, nullptr)) {
        at += n;
        left -= n;
      }
      if (left)
        return;
    }
  });
  c->waiting = std::thread([raw, this] {
    WaitForSingleObject(raw->process, INFINITE);
    DWORD code = 0;
    GetExitCodeProcess(raw->process, &code);
    std::lock_guard hold(raw->lock);
    if (raw->closing)
      return;
    QMetaObject::invokeMethod(
        this,
        [this, raw, code] {
          if (console.get() == raw)
            ended(code);
        },
        Qt::QueuedConnection);
  });
  writeReady();
  monitor.start();
}
void Terminal::ended(quint32 code) { finish(tr("Exited (%1)").arg(int(code))); }

void Terminal::writeReady() {
  if (!console || output.isEmpty())
    return;
  {
    std::lock_guard hold(console->lock);
    console->queue += std::exchange(output, {});
  }
  console->wake.notify_all();
}
void Terminal::resizePty() {
  if (console && console->pty)
    of<Resize>("ResizePseudoConsole")(console->pty, {SHORT(cols), SHORT(lines)});
}

// Whether a program runs in the shell.
void Terminal::refresh() {
  if (!console)
    return;
  bool job = false;
  const HANDLE all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
  if (all != INVALID_HANDLE_VALUE) {
    PROCESSENTRY32W entry{};
    entry.dwSize = sizeof(entry);
    for (BOOL more = Process32FirstW(all, &entry); more && !job; more = Process32NextW(all, &entry))
      job = entry.th32ParentProcessID == console->id && _wcsicmp(entry.szExeFile, L"conhost.exe");
    CloseHandle(all);
  }
  if (hasJob != job) {
    hasJob = job;
    emit stateChanged();
  }
}
