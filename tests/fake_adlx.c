/* A stand-in for the Radeon driver interface, to test src/sys/radeon.rs without an AMD card.
 *
 * It is built against AMD's own headers, so every function sits where the real driver has it:
 *   git clone https://github.com/GPUOpen-LibrariesAndSDKs/ADLX
 *   x86_64-w64-mingw32-gcc -shared -I ADLX tests/fake_adlx.c -o amdadlx64.dll
 * Put the result into C:\windows\system32 of a Wine prefix. Never do that on a real Windows PC:
 * it would replace a driver file.
 *
 * The limit is kept in C:\fake_adlx.txt, because the change is made by another process.
 * FAKE_ADLX selects a case: nocard, integrated, locked, auto, ignore, fail, hot, and cached, in
 * which a running program does not notice that another one changed the limit. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <wchar.h>

#include "SDK/Include/ADLX.h"
#include "SDK/Include/IGPUManualPowerTuning.h"
#include "SDK/Include/IGPUTuning.h"
#include "SDK/Include/IPerformanceMonitoring.h"

#define STATE "C:\\fake_adlx.txt"
#define LOWEST -10
#define HIGHEST 20

static int running; /* between ADLXInitialize and ADLXTerminate */
static adlx_int seen; /* the limit at the start, for the case "cached" */
static long objects; /* counted references that were handed out and not released */

static int mode(const char *name)
{
    const char *now = getenv("FAKE_ADLX");
    return now && !strcmp(now, name);
}

static adlx_int load(void)
{
    int value = 0;
    FILE *file = fopen(STATE, "r");
    if (file) {
        if (fscanf(file, "%d", &value) != 1) value = 0;
        fclose(file);
    }
    return value;
}

#define COUNTED(T)                                                                    \
    static adlx_long ADLX_STD_CALL T##_acquire(T *self) { (void)self; return ++objects; } \
    static adlx_long ADLX_STD_CALL T##_release(T *self) { (void)self; return --objects; }

COUNTED(IADLXGPU)
COUNTED(IADLXGPUList)
COUNTED(IADLXGPUMetrics)
COUNTED(IADLXPerformanceMonitoringServices)
COUNTED(IADLXGPUTuningServices)
COUNTED(IADLXManualPowerTuning)
COUNTED(IADLXInterface)

/* Power */
static ADLX_RESULT ADLX_STD_CALL power_range(IADLXManualPowerTuning *self, ADLX_IntRange *range)
{
    range->minValue = LOWEST;
    range->maxValue = HIGHEST;
    range->step = 1;
    return ADLX_OK;
}
static ADLX_RESULT ADLX_STD_CALL power_get(IADLXManualPowerTuning *self, adlx_int *value)
{
    *value = mode("cached") ? seen : load();
    return ADLX_OK;
}
static ADLX_RESULT ADLX_STD_CALL power_set(IADLXManualPowerTuning *self, adlx_int value)
{
    if (mode("auto")) return ADLX_RESET_NEEDED;
    if (mode("ignore")) return ADLX_OK;
    if (value < LOWEST || value > HIGHEST) return ADLX_INVALID_ARGS;
    FILE *file = fopen(STATE, "w");
    if (!file) return ADLX_FAIL;
    fprintf(file, "%d", (int)value);
    fclose(file);
    seen = value;
    return ADLX_OK;
}
static IADLXManualPowerTuningVtbl power_table = {
    .Acquire = IADLXManualPowerTuning_acquire,
    .Release = IADLXManualPowerTuning_release,
    .GetPowerLimitRange = power_range,
    .GetPowerLimit = power_get,
    .SetPowerLimit = power_set,
};
static IADLXManualPowerTuning power = {&power_table};

/* What the tuning service returns has to be asked for the power setting by name. */
static ADLX_RESULT ADLX_STD_CALL general_query(IADLXInterface *self, const wchar_t *id, void **out)
{
    if (wcscmp(id, IID_IADLXManualPowerTuning())) return ADLX_UNKNOWN_INTERFACE;
    *out = &power;
    objects++;
    return ADLX_OK;
}
static IADLXInterfaceVtbl general_table = {
    .Acquire = IADLXInterface_acquire,
    .Release = IADLXInterface_release,
    .QueryInterface = general_query,
};
static IADLXInterface general = {&general_table};

/* Cards: one inside the processor first, then the separate one. */
static ADLX_RESULT ADLX_STD_CALL gpu_type(IADLXGPU *self, ADLX_GPU_TYPE *type);
static ADLX_RESULT ADLX_STD_CALL gpu_name(IADLXGPU *self, const char **name);
static ADLX_RESULT ADLX_STD_CALL gpu_pnp(IADLXGPU *self, const char **pnp);
static IADLXGPUVtbl gpu_table = {
    .Acquire = IADLXGPU_acquire,
    .Release = IADLXGPU_release,
    .Type = gpu_type,
    .Name = gpu_name,
    .PNPString = gpu_pnp,
};
static IADLXGPU cards[2] = {{&gpu_table}, {&gpu_table}};

static ADLX_RESULT ADLX_STD_CALL gpu_type(IADLXGPU *self, ADLX_GPU_TYPE *type)
{
    *type = self == &cards[1] ? GPUTYPE_DISCRETE : GPUTYPE_INTEGRATED;
    return ADLX_OK;
}
static ADLX_RESULT ADLX_STD_CALL gpu_name(IADLXGPU *self, const char **name)
{
    *name = self == &cards[1] ? "AMD Radeon RX 7600 XT" : "AMD Radeon(TM) Graphics";
    return ADLX_OK;
}
static ADLX_RESULT ADLX_STD_CALL gpu_pnp(IADLXGPU *self, const char **pnp)
{
    *pnp = self == &cards[1] ? "PCI\\VEN_1002&DEV_7480" : "PCI\\VEN_1002&DEV_164E";
    return ADLX_OK;
}

static adlx_uint ADLX_STD_CALL list_size(IADLXGPUList *self)
{
    return mode("nocard") ? 0 : mode("integrated") ? 1 : 2;
}
static ADLX_RESULT ADLX_STD_CALL list_at(IADLXGPUList *self, const adlx_uint at, IADLXGPU **out)
{
    if (at >= list_size(self)) return ADLX_INVALID_ARGS;
    *out = &cards[at];
    objects++;
    return ADLX_OK;
}
static IADLXGPUListVtbl list_table = {
    .Acquire = IADLXGPUList_acquire,
    .Release = IADLXGPUList_release,
    .Size = list_size,
    .At_GPUList = list_at,
};
static IADLXGPUList list = {&list_table};

/* Sensors: heat follows the limit. The integrated card has no hotspot, board power or fan. */
static IADLXGPU *measured;
static ADLX_RESULT ADLX_STD_CALL edge(IADLXGPUMetrics *self, adlx_double *value)
{
    *value = 71.0 + load();
    return ADLX_OK;
}
static ADLX_RESULT ADLX_STD_CALL hotspot(IADLXGPUMetrics *self, adlx_double *value)
{
    if (measured != &cards[1]) return ADLX_NOT_SUPPORTED;
    *value = (mode("hot") ? 99.0 : 88.0) + load();
    return ADLX_OK;
}
static ADLX_RESULT ADLX_STD_CALL chip_watts(IADLXGPUMetrics *self, adlx_double *value)
{
    *value = 33.0;
    return ADLX_OK;
}
static ADLX_RESULT ADLX_STD_CALL board_watts(IADLXGPUMetrics *self, adlx_double *value)
{
    if (measured != &cards[1]) return ADLX_NOT_SUPPORTED;
    *value = 190.0 * (100 + load()) / 100;
    return ADLX_OK;
}
static ADLX_RESULT ADLX_STD_CALL fan(IADLXGPUMetrics *self, adlx_int *value)
{
    if (measured != &cards[1]) return ADLX_NOT_SUPPORTED;
    *value = 1450;
    return ADLX_OK;
}
static IADLXGPUMetricsVtbl metrics_table = {
    .Acquire = IADLXGPUMetrics_acquire,
    .Release = IADLXGPUMetrics_release,
    .GPUTemperature = edge,
    .GPUHotspotTemperature = hotspot,
    .GPUPower = chip_watts,
    .GPUTotalBoardPower = board_watts,
    .GPUFanSpeed = fan,
};
static IADLXGPUMetrics metrics = {&metrics_table};

static ADLX_RESULT ADLX_STD_CALL current(IADLXPerformanceMonitoringServices *self, IADLXGPU *gpu,
                                         IADLXGPUMetrics **out)
{
    measured = gpu;
    *out = &metrics;
    objects++;
    return ADLX_OK;
}
static IADLXPerformanceMonitoringServicesVtbl monitoring_table = {
    .Acquire = IADLXPerformanceMonitoringServices_acquire,
    .Release = IADLXPerformanceMonitoringServices_release,
    .GetCurrentGPUMetrics = current,
};
static IADLXPerformanceMonitoringServices monitoring = {&monitoring_table};

static ADLX_RESULT ADLX_STD_CALL power_supported(IADLXGPUTuningServices *self, IADLXGPU *gpu,
                                                 adlx_bool *supported)
{
    *supported = gpu == &cards[1] && !mode("locked");
    return ADLX_OK;
}
static ADLX_RESULT ADLX_STD_CALL power_open(IADLXGPUTuningServices *self, IADLXGPU *gpu,
                                            IADLXInterface **out)
{
    *out = &general;
    objects++;
    return ADLX_OK;
}
static IADLXGPUTuningServicesVtbl tuning_table = {
    .Acquire = IADLXGPUTuningServices_acquire,
    .Release = IADLXGPUTuningServices_release,
    .IsSupportedManualPowerTuning = power_supported,
    .GetManualPowerTuning = power_open,
};
static IADLXGPUTuningServices tuning = {&tuning_table};

/* The real driver would crash or worse here. */
static void must_run(void)
{
    if (running) return;
    FILE *file = fopen("C:\\fake_adlx_misused.txt", "w");
    if (file) fclose(file);
    exit(9);
}

static ADLX_RESULT ADLX_STD_CALL get_gpus(IADLXSystem *self, IADLXGPUList **out)
{
    must_run();
    *out = &list;
    objects++;
    return ADLX_OK;
}
static ADLX_RESULT ADLX_STD_CALL get_tuning(IADLXSystem *self, IADLXGPUTuningServices **out)
{
    *out = &tuning;
    objects++;
    return ADLX_OK;
}
static ADLX_RESULT ADLX_STD_CALL get_monitoring(IADLXSystem *self,
                                                IADLXPerformanceMonitoringServices **out)
{
    *out = &monitoring;
    objects++;
    return ADLX_OK;
}
static IADLXSystemVtbl system_table = {
    .GetGPUs = get_gpus,
    .GetGPUTuningServices = get_tuning,
    .GetPerformanceMonitoringServices = get_monitoring,
};
static IADLXSystem adlx_system = {&system_table};

__declspec(dllexport) ADLX_RESULT ADLX_CDECL_CALL ADLXInitialize(adlx_uint64 version,
                                                                 IADLXSystem **out)
{
    if (mode("fail")) return ADLX_ADL_INIT_ERROR;
    if (version >> 48 != 1) return ADLX_BAD_VER;
    if (running) {
        *out = &adlx_system;
        return ADLX_ALREADY_INITIALIZED;
    }
    running = 1;
    seen = load();
    *out = &adlx_system;
    return ADLX_OK;
}
__declspec(dllexport) ADLX_RESULT ADLX_CDECL_CALL ADLXTerminate(void)
{
    running = 0;
    if (objects) fprintf(stderr, "fake adlx: %ld objects were not released\n", objects);
    return objects ? ADLX_ORPHAN_OBJECTS : ADLX_OK;
}
