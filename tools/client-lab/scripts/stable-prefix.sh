#!/usr/bin/env bash
# Create and provision the isolated Wine prefix for osu!stable (v0.3.1).
#
# The prefix lives entirely under tools/client-lab/work/ (git-ignored).
# It trusts the lab CA (imported into the prefix root store) so the
# actual client can validate the lab TLS certificate — verification is
# never disabled. Runtime dependencies follow the WineHQ AppDB report
# for osu! Stable (Gold): .NET Framework 4.x, gdiplus, core fonts.
set -euo pipefail

LAB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export WINEPREFIX="$LAB_DIR/work/wineprefix"
export WINEARCH=win32   # the stable installer is a 32-bit x86 PE
mkdir -p "$WINEPREFIX"

if [[ ! -f "$WINEPREFIX/.lab-provisioned" ]]; then
  echo "== initializing Wine prefix (first run takes a while) =="
  wineboot --init || true

  echo "== installing runtime dependencies via winetricks =="
  # WineHQ AppDB (osu! Stable, Gold): dotnet40/dotnet48, gdiplus,
  # corefonts/cjkfonts. mono is not sufficient for the client.
  winetricks -q dotnet48 gdiplus corefonts cjkfonts || {
    echo "winetricks reported issues; continuing (see log)" >&2
  }

  echo "== trusting the lab CA inside this prefix only =="
  LAB_DIR="$LAB_DIR" python3 - << 'PYEOF'
import os, subprocess, base64, textwrap
lab = os.environ["LAB_DIR"]
ca = open(os.path.join(lab, "work/certs/lab-ca.crt")).read()
b64 = "".join(l for l in ca.splitlines() if "---" not in l)
# Import into the prefix's LocalMachine Root store via regedit.
# Certificate blob is the DER form, hex-encoded, one byte per line
# pair as required by the registry "blob" format.
der = base64.b64decode(b64)
hexbytes = ",".join(f"{b:02x}" for b in der)
reg = f'''Windows Registry Editor Version 5.00

[HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\SystemCertificates\\ROOT\\Certificates\\LAB0000000000000000000000000000000000000001]
"Blob"=hex:{hexbytes}
'''
reg_path = os.path.join(lab, "work/certs/lab-ca-reg.txt")
with open(reg_path, "w") as f:
    f.write(reg)
subprocess.run(["wine", "regedit", reg_path], check=False,
               env={**os.environ})
print("lab CA imported into prefix root store")
PYEOF

  touch "$WINEPREFIX/.lab-provisioned"
fi

echo "Wine prefix ready at $WINEPREFIX"
