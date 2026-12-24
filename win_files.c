// Native dialog helpers for SavesBinder: thin wrappers over the Win32 common
// dialogs so Blood code never has to lay out @repr(C) structs itself.
#include <windows.h>
#include <shellapi.h>
#include <shlobj.h>
#include <commdlg.h>
#include <ole2.h>
#include <stdint.h>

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