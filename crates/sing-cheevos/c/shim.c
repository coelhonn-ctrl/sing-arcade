/* Ponte mínima entre o Sing Arcade e o rcheevos (RetroAchievements).
   Um jogo por processo, então o estado é global. */
#include "rc_runtime.h"
#include "rc_hash.h"
#include "rc_consoles.h"
#include "src/rc_libretro.h"
#include "src/rhash/md5.h"
#include <string.h>
#include <stdio.h>

typedef void* (*sc_mem_fn)(unsigned id);
typedef size_t (*sc_size_fn)(unsigned id);

static sc_mem_fn g_mem;
static sc_size_fn g_size;
static rc_runtime_t* g_rt;
static rc_libretro_memory_regions_t g_regions;
static uint32_t g_trig[64];
static int g_ntrig;

static void RC_CCONV core_info(uint32_t id, rc_libretro_core_memory_info_t* info) {
  info->data = g_mem ? (uint8_t*)g_mem(id) : NULL;
  info->size = g_size ? g_size(id) : 0;
}

static uint32_t RC_CCONV peek(uint32_t addr, uint32_t n, void* ud) {
  uint8_t b[4] = {0, 0, 0, 0};
  (void)ud;
  if (n > 4 || rc_libretro_memory_read(&g_regions, addr, b, n) < n) return 0;
  return (uint32_t)b[0] | ((uint32_t)b[1] << 8) | ((uint32_t)b[2] << 16) | ((uint32_t)b[3] << 24);
}

static void RC_CCONV on_event(const rc_runtime_event_t* e) {
  if (e->type == RC_RUNTIME_EVENT_ACHIEVEMENT_TRIGGERED && g_ntrig < 64) g_trig[g_ntrig++] = e->id;
}

/* devolve o tamanho total da memória achada (0 = núcleo não expõe memória) */
size_t sc_init(uint32_t console, const void* mmap, sc_mem_fn m, sc_size_fn s) {
  g_mem = m; g_size = s;
  memset(&g_regions, 0, sizeof(g_regions));
  rc_libretro_memory_init(&g_regions, (const struct retro_memory_map*)mmap, core_info, console);
  if (!g_rt) g_rt = rc_runtime_alloc();
  return g_regions.total_size;
}

int sc_add(uint32_t id, const char* memaddr) { return g_rt ? rc_runtime_activate_achievement(g_rt, id, memaddr, NULL, 0) : -1; }

int sc_frame(uint32_t* out, int max) {
  int i, n;
  if (!g_rt) return 0;
  g_ntrig = 0;
  rc_runtime_do_frame(g_rt, on_event, peek, NULL, NULL);
  n = g_ntrig < max ? g_ntrig : max;
  for (i = 0; i < n; i++) { out[i] = g_trig[i]; rc_runtime_deactivate_achievement(g_rt, g_trig[i]); }
  return n;
}

void sc_reset(void) { if (g_rt) rc_runtime_reset(g_rt); }

void sc_free(void) {
  if (g_rt) { rc_runtime_destroy(g_rt); g_rt = NULL; }
  rc_libretro_memory_destroy(&g_regions);
}

static void hash_init(void) {
  static int done = 0;
  if (!done) { rc_hash_init_default_cdreader(); done = 1; }
}

int sc_hash_file(uint32_t console, const char* path, char out[33]) { hash_init(); return rc_hash_generate_from_file(out, console, path); }
int sc_hash_buf(uint32_t console, const uint8_t* buf, size_t len, char out[33]) { hash_init(); return rc_hash_generate_from_buffer(out, console, buf, len); }

void sc_md5(const uint8_t* data, size_t len, char out[33]) {
  md5_state_t st; md5_byte_t d[16]; int i;
  md5_init(&st); md5_append(&st, data, (int)len); md5_finish(&st, d);
  for (i = 0; i < 16; i++) sprintf(out + i * 2, "%02x", d[i]);
  out[32] = 0;
}
