"""Run one row in its own process and retain Darwin wait4 high-water RSS in bytes."""
import json, os, sys, time
from pathlib import Path

assert sys.platform == "darwin"
row = Path(sys.argv[1])
cmd = sys.argv[2:]
env = {k: os.environ[k] for k in ("RAYON_NUM_THREADS", "PCS_TRACE") if k in os.environ}
start = time.monotonic()
pid = os.posix_spawn(cmd[0], cmd, os.environ)
_,status,r = os.wait4(pid,0)
info = dict(command=cmd, env=env, exit_status=os.waitstatus_to_exitcode(status),
            wall_s=time.monotonic()-start, peak_rss_bytes=r.ru_maxrss,
            user_s=r.ru_utime, sys_s=r.ru_stime, pageins=r.ru_majflt, swaps=r.ru_nswap)
row.write_text(json.dumps(info,indent=2)+"\n")
sys.exit(0 if status==0 else 1)
