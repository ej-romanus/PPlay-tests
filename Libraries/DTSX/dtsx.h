#pragma once
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef struct smpv_dtsx smpv_dtsx;
smpv_dtsx *smpv_dtsx_open(int sure);
int smpv_dtsx_feed(smpv_dtsx *,const uint8_t *,int,const int32_t **);
int smpv_dtsx_rate(const smpv_dtsx *);
void smpv_dtsx_close(smpv_dtsx *);
#ifdef __cplusplus
}
#endif
