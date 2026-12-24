// Native dialog helpers for SavesBinder: thin wrappers over the Win32 common
// dialogs so Blood code never has to lay out @repr(C) structs itself.
#include <windows.h>
#include <shellapi.h>
#include <shlobj.h>
#include <commdlg.h>
#include <ole2.h>
#include <stdint.h>

// The installed Blood toolchain links the console subsystem; detach the console
// before the window opens so launching from Explorer shows no terminal window.
__attribute__((constructor)) static void savesb_detach_console(void) {
    FreeConsole();
}

// SHBrowseForFolderW with a fixed title; returns a PIDL or 0 when cancelled.
uint64_t savesb_pick_folder(const uint16_t* title_w, uint32_t flags) {
    BROWSEINFOW bi;
    ZeroMemory(&bi, sizeof(bi));
    bi.lpszTitle = (LPCWSTR)title_w;
    bi.ulFlags = flags;
    return (uint64_t)(uintptr_t)SHBrowseForFolderW(&bi);
}

// Converts a PIDL to a NUL-terminated wide path; 1 on success.
int32_t savesb_id_to_path(uint64_t pidl, uint16_t* buf, uint32_t cap) {
    return SHGetPathFromIDListW((PIDLIST_ABSOLUTE)(uintptr_t)pidl, (LPWSTR)buf) ? 1 : 0;
}

void savesb_free_pidl(uint64_t pidl) {
    CoTaskMemFree((void*)(uintptr_t)pidl);
}

// GetOpenFileNameW over the caller's buffers; returns 1 when a file was picked.
int32_t savesb_pick_file(const uint16_t* title_w, const uint16_t* filter_w,
                         uint16_t* file_buf, uint32_t cap) {
    OPENFILENAMEW ofn;
    ZeroMemory(&ofn, sizeof(ofn));
    ofn.lStructSize = sizeof(ofn);
    ofn.lpstrFilter = (LPCWSTR)filter_w;
    ofn.nMaxCustFilter = 0;
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = (LPWSTR)file_buf;
    ofn.nMaxFile = cap;
    ofn.lpstrTitle = (LPCWSTR)title_w;
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_EXPLORER;
    return GetOpenFileNameW(&ofn) ? 1 : 0;
}

// Wheel scrolling: this pkg/ui build never delivers WM_MOUSEWHEEL to
// View.on_input, so a global low-level mouse hook accumulates detents and the
// UI polls them on a timer.
static int g_wheel_detents = 0;
static HHOOK g_wheel_hook = NULL;

static LRESULT CALLBACK savesb_wheel_proc(int code, WPARAM wp, LPARAM lp) {
    // WM_MOUSEWHEEL reports positive delta for scrolling up; scroll_offset grows downward.
    if (code >= 0 && wp == WM_MOUSEWHEEL) {
        DWORD foreground_pid = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), &foreground_pid);
        if (foreground_pid == GetCurrentProcessId()) {
            MSLLHOOKSTRUCT* info = (MSLLHOOKSTRUCT*)lp;
            g_wheel_detents -= GET_WHEEL_DELTA_WPARAM(info->mouseData) / WHEEL_DELTA;
        }
    }
    return CallNextHookEx(g_wheel_hook, code, wp, lp);
}

void savesb_wheel_hook_start(void) {
    if (g_wheel_hook == NULL) {
        // WH_MOUSE_LL is global and requires the executable's module handle;
        // callbacks arrive on the installing (UI) thread's message loop.
        g_wheel_hook = SetWindowsHookExW(WH_MOUSE_LL, savesb_wheel_proc, GetModuleHandleW(NULL), 0);
    }
}

// Consumed wheel detents since the last poll; positive scrolls down.
int32_t savesb_wheel_poll(void) {
    int32_t detents = g_wheel_detents;
    g_wheel_detents = 0;
    return detents;
}