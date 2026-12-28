/* SPDX-License-Identifier: MIT
 * Part of Ailsa-Desk. Linked into the Windows builds of the engines, whose own source stays unchanged.
 *
 * Switches every C stream to binary mode before main() runs, so that the engines write the same bytes
 * (LF line ends) as on macOS and Linux. They accept CRLF input without help. */
#include <fcntl.h>
#include <io.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((constructor)) static void engine_binary_mode(void)
{
    _set_fmode(_O_BINARY);
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
    _setmode(_fileno(stderr), _O_BINARY);
}
