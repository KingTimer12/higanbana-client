/* mac_keys.h — keyCode do macOS (kVK_*) -> virtual key do Windows (o que hg_event.u.key carrega). */
#ifndef HG_MAC_KEYS_H
#define HG_MAC_KEYS_H
#include <stdint.h>

/* `ascii`: tecla sem modificadores no layout atual (charactersIgnoringModifiers), 0 se não houver.
 * Letras e dígitos seguem o layout (como o VK do Windows); o resto vem da posição física. */
uint32_t hg__mac_vk(uint16_t key_code, uint32_t ascii);

/* VKs dos modificadores (flagsChanged). */
#define HG_VK_SHIFT   0x10u
#define HG_VK_CONTROL 0x11u
#define HG_VK_MENU    0x12u
#define HG_VK_CAPITAL 0x14u
#define HG_VK_LWIN    0x5Bu
#define HG_VK_RWIN    0x5Cu
#endif
