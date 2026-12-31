/* A stand-in for the Windows usage counters, to test src/sys/gpu_load.rs under Wine, which has no
 * "GPU Engine" counters. It lists every running program that is named in FAKE_GPU, for example
 * FAKE_GPU="cs2.exe=71,3D;chrome.exe=9,VideoDecode".
 *
 *   x86_64-w64-mingw32-gcc -shared tests/fake_pdh.c -o pdh.dll
 * Put it beside netlane.exe and run with WINEDLLOVERRIDES=pdh=n. */
#include <windows.h>
#include <pdh.h>
#include <pdhmsg.h>
#include <stdio.h>
#include <tlhelp32.h>
#include <wchar.h>

static int collected;

__declspec(dllexport) PDH_STATUS WINAPI PdhOpenQueryW(LPCWSTR source, DWORD_PTR user, PDH_HQUERY *q)
{
    *q = (PDH_HQUERY)1;
    return ERROR_SUCCESS;
}
__declspec(dllexport) PDH_STATUS WINAPI PdhAddEnglishCounterW(PDH_HQUERY q, LPCWSTR path,
                                                              DWORD_PTR user, PDH_HCOUNTER *c)
{
    if (q != (PDH_HQUERY)1 || wcscmp(path, L"\\GPU Engine(*)\\Utilization Percentage"))
        return PDH_CSTATUS_NO_OBJECT;
    *c = (PDH_HCOUNTER)2;
    return ERROR_SUCCESS;
}
__declspec(dllexport) PDH_STATUS WINAPI PdhCollectQueryData(PDH_HQUERY q)
{
    collected++;
    return ERROR_SUCCESS;
}
__declspec(dllexport) PDH_STATUS WINAPI PdhCloseQuery(PDH_HQUERY q) { return ERROR_SUCCESS; }

__declspec(dllexport) PDH_STATUS WINAPI PdhGetFormattedCounterArrayW(
    PDH_HCOUNTER c, DWORD format, LPDWORD bytes, LPDWORD count, PPDH_FMT_COUNTERVALUE_ITEM_W items)
{
    static struct { wchar_t name[128]; double value; } found[64];
    DWORD n = 0, needed;
    char setting[1024] = "";
    if (c != (PDH_HCOUNTER)2 || format != PDH_FMT_DOUBLE) return PDH_INVALID_ARGUMENT;
    if (collected < 2) return PDH_INVALID_DATA;
    GetEnvironmentVariableA("FAKE_GPU", setting, sizeof setting);
    for (char *entry = strtok(setting, ";"); entry; entry = strtok(NULL, ";")) {
        char exe[64], part[32];
        double value;
        if (sscanf(entry, "%63[^=]=%lf,%31s", exe, &value, part) != 3) continue;
        HANDLE all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        PROCESSENTRY32 p = {.dwSize = sizeof p};
        for (BOOL more = Process32First(all, &p); more && n < 64; more = Process32Next(all, &p)) {
            if (_stricmp(p.szExeFile, exe)) continue;
            swprintf(found[n].name, 128, L"pid_%lu_luid_0x00000000_0x0000D3A2_phys_0_eng_0_engtype_%hs",
                     p.th32ProcessID, part);
            found[n++].value = value;
        }
        CloseHandle(all);
    }
    if (!n) return PDH_NO_DATA;
    needed = n * (sizeof *items + sizeof found[0].name);
    *count = n;
    if (!items || *bytes < needed) {
        *bytes = needed;
        return PDH_MORE_DATA;
    }
    wchar_t *names = (wchar_t *)(items + n);
    for (DWORD i = 0; i < n; i++, names += 128) {
        wcscpy(names, found[i].name);
        items[i].szName = names;
        items[i].FmtValue.CStatus = PDH_CSTATUS_VALID_DATA;
        items[i].FmtValue.doubleValue = found[i].value;
    }
    return ERROR_SUCCESS;
}
