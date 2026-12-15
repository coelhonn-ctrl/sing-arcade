/* Ponte do log do núcleo: a interface de log do libretro é variádica (printf), coisa que o Rust estável
 * não sabe receber. Aqui o texto é formatado e entregue pronto ao Rust. */
#include <stdarg.h>
#include <stdio.h>
extern void sing_log_rust(int level, const char *msg);
void sing_log_cb(int level, const char *fmt, ...) {
  char buf[2048];
  va_list ap;
  va_start(ap, fmt);
  vsnprintf(buf, sizeof buf, fmt, ap);
  va_end(ap);
  sing_log_rust(level, buf);
}
