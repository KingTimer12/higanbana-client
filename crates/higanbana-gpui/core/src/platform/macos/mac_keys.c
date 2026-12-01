/* mac_keys.c — tabela kVK_* (Carbon/HIToolbox Events.h) -> VK_* do Windows. */
#include "mac_keys.h"

static const uint8_t k_table[128] = {
    /* 0x00 A S D F H G Z X */ 'A', 'S', 'D', 'F', 'H', 'G', 'Z', 'X',
    /* 0x08 C V ? B Q W E R */ 'C', 'V', 0, 'B', 'Q', 'W', 'E', 'R',
    /* 0x10 Y T 1 2 3 4 6 5 */ 'Y', 'T', '1', '2', '3', '4', '6', '5',
    /* 0x18 = 9 7 - 8 0 ] O */ 0xBB, '9', '7', 0xBD, '8', '0', 0xDD, 'O',
    /* 0x20 U [ I P Ret L J ' */ 'U', 0xDB, 'I', 'P', 0x0D, 'L', 'J', 0xDE,
    /* 0x28 K ; \ , / N M . */ 'K', 0xBA, 0xDC, 0xBC, 0xBF, 'N', 'M', 0xBE,
    /* 0x30 Tab Spc ` Bksp ? Esc RCmd Cmd */ 0x09, 0x20, 0xC0, 0x08, 0, 0x1B, 0x5C, 0x5B,
    /* 0x38 Shift Caps Opt Ctrl RShift ROpt RCtrl Fn */ 0x10, 0x14, 0x12, 0x11, 0x10, 0x12, 0x11, 0,
    /* 0x40 F17 Kp. ? Kp* ? Kp+ ? Clear */ 0x80, 0x6E, 0, 0x6A, 0, 0x6B, 0, 0x0C,
    /* 0x48 VolUp VolDn Mute Kp/ KpEnter ? Kp- F18 */ 0xAF, 0xAE, 0xAD, 0x6F, 0x0D, 0, 0x6D, 0x81,
    /* 0x50 F19 Kp= Kp0 Kp1 Kp2 Kp3 Kp4 Kp5 */ 0x82, 0xBB, 0x60, 0x61, 0x62, 0x63, 0x64, 0x65,
    /* 0x58 Kp6 Kp7 F20 Kp8 Kp9 ? ? ? */ 0x66, 0x67, 0x83, 0x68, 0x69, 0, 0, 0,
    /* 0x60 F5 F6 F7 F3 F8 F9 ? F11 */ 0x74, 0x75, 0x76, 0x72, 0x77, 0x78, 0, 0x7A,
    /* 0x68 ? F13 F16 F14 ? F10 ? F12 */ 0, 0x7C, 0x7F, 0x7D, 0, 0x79, 0, 0x7B,
    /* 0x70 ? F15 Help Home PgUp FwdDel F4 End */ 0, 0x7E, 0x2D, 0x24, 0x21, 0x2E, 0x73, 0x23,
    /* 0x78 F2 PgDn F1 Left Right Down Up ? */ 0x71, 0x22, 0x70, 0x25, 0x27, 0x28, 0x26, 0,
};

/* Teclas cujo VK segue o layout quando o caractere é letra/dígito. */
static int layout_key(uint16_t code) {
    return code <= 0x2F && code != 0x24 && code != 0x30; /* bloco alfanumérico, menos Return/Tab */
}

uint32_t hg__mac_vk(uint16_t key_code, uint32_t ascii) {
    if (layout_key(key_code)) {
        if (ascii >= 'a' && ascii <= 'z') return ascii - 'a' + 'A';
        if ((ascii >= 'A' && ascii <= 'Z') || (ascii >= '0' && ascii <= '9')) return ascii;
    }
    /* Fora da tabela: VK cru = 0x100 + keyCode (vira Key::Other, sem colidir com VKs reais). */
    uint32_t vk = key_code < 128 ? k_table[key_code] : 0;
    return vk ? vk : 0x100u + key_code;
}
