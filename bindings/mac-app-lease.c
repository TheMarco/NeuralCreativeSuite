// Linked only into the signed Mac front ends. NSRunningApplication cannot
// see a document open in another login session. Share a lock on this exact
// executable for its lifetime, including while offline and before opening Hub.
#include <CoreFoundation/CoreFoundation.h>
#include <fcntl.h>
#include <libproc.h>
#include <crt_externs.h>
#include <string.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <unistd.h>

__attribute__((constructor, used))
void neural_app_hold_launch_lease(void) {
    char path[PROC_PIDPATHINFO_MAXSIZE] = {0};
    if (proc_pidpath(getpid(), path, sizeof(path)) <= 0 ||
        !strstr(path, ".app/Contents/MacOS/")) return;
    // The NeuralChroma stdio bridge can stay idle for the lifetime of an
    // external MCP host. It never opens a document or enters the GUI. Only
    // this specific entry point may run without pinning the editor on disk.
    const char *exe = strrchr(path, '/');
    if (exe && strcmp(exe, "/gimp-next-desktop") == 0 &&
        *_NSGetArgc() >= 2 && strcmp((*_NSGetArgv())[1], "--mcp-stdio") == 0)
        return;
    // The kernel releases this descriptor on exit. Workers must not inherit it.
    int fd = open(path, O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK);
    struct stat file, current;
    if (fd >= 0 && flock(fd, LOCK_SH | LOCK_NB) == 0 &&
        fstat(fd, &file) == 0 && S_ISREG(file.st_mode) &&
        lstat(path, &current) == 0 && current.st_dev == file.st_dev &&
        current.st_ino == file.st_ino) return;
    if (fd >= 0) close(fd);
    CFUserNotificationDisplayAlert(0, kCFUserNotificationCautionAlertLevel,
        NULL, NULL, NULL, CFSTR("This app is being updated or can’t be opened."),
        CFSTR("Wait for setup to finish, then reopen the app from Neural Creative Suite in Applications."),
        CFSTR("OK"), NULL, NULL, NULL);
    _exit(1);
}
