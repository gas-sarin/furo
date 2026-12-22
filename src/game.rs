pub const RESTORE: &str = "/data/local/tmp/furo_restore.sh";

#[derive(Clone)]
pub struct Game { pub pkg: String, pub escala: u32, pub fps: u32, pub hz: u32, pub perf: bool, pub dnd: bool, pub matar: bool }

impl Game {
    pub fn new(pkg: &str) -> Self {
        Game { pkg: pkg.into(), escala: 100, fps: 0, hz: 0, perf: true, dnd: true, matar: true }
    }
    pub fn save(&self) -> String {
        format!("{}|{}|{}|{}|{}|{}|{}", self.pkg, self.escala, self.fps, self.hz,
            self.perf as u8, self.dnd as u8, self.matar as u8)
    }
    pub fn load(l: &str) -> Option<Self> {
        let v: Vec<&str> = l.split('|').collect();
        if v.len() != 7 { return None; }
        Some(Game { pkg: v[0].into(), escala: v[1].parse().ok()?, fps: v[2].parse().ok()?,
            hz: v[3].parse().ok()?, perf: v[4] == "1", dnd: v[5] == "1", matar: v[6] == "1" })
    }

    pub fn script(&self) -> String {
        let mut s = format!("G='{}'\nR={RESTORE}\n", self.pkg);
        // sai do cgroup do app para não morrer junto
        s += r#"echo $$ > /sys/fs/cgroup/cgroup.procs 2>/dev/null
[ -f $R ] && sh $R
: > $R
save(){ v=$(settings get $1 $2); if [ "$v" = null ]; then echo "settings delete $1 $2"; else echo "settings put $1 $2 $v"; fi >>$R; }
for k in window_animation_scale transition_animation_scale animator_duration_scale; do save global $k; settings put global $k 0; done
cmd game reset $G
echo "cmd game reset $G" >>$R
"#;
        let mut a = String::new();
        if self.escala < 100 { a += &format!(" --downscale {:.1}", self.escala as f32 / 100.0); }
        if self.fps > 0 { a += &format!(" --fps {}", self.fps); }
        if a.is_empty() { s += "cmd game mode performance $G\n"; }
        else { s += &format!("cmd game set{a} $G\ncmd game mode custom $G\n"); }
        if self.hz > 0 {
            s += &format!("for k in peak_refresh_rate min_refresh_rate; do save system $k; settings put system $k {}; done\n", self.hz);
        }
        if self.perf {
            s += r#"for f in /sys/devices/system/cpu/cpufreq/policy*/scaling_governor; do [ $(id -u) = 0 ] || break; echo "echo $(cat $f) > $f" >>$R; echo performance > $f; done
cmd power set-fixed-performance-mode-enabled true
echo "cmd power set-fixed-performance-mode-enabled false" >>$R
"#;
        }
        if self.dnd { s += "cmd notification set_dnd on\necho 'cmd notification set_dnd off' >>$R\n"; }
        if self.matar {
            s += r#"IME=$(settings get secure default_input_method | cut -d/ -f1)
HOME_APP=$(cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.HOME | tail -1 | cut -d/ -f1)
T=$(stat -c %u /data/data/com.termux 2>/dev/null)
for p in $(pm list packages -3 -e | cut -d: -f2); do
 case $p in $G|$IME|$HOME_APP|me.weishu.kernelsu) [ $p != com.termux ] && continue;; esac
 am force-stop $p
 echo "pm unsuspend $p" >>$R
 pm suspend $p >/dev/null
done
[ -n "$T" ] && pkill -9 -u $T
[ $(id -u) = 0 ] && pkill shizuku_server
"#;
        }
        s += r#"am kill-all
sync; echo 3 > /proc/sys/vm/drop_caches
monkey -p $G -c android.intent.category.LAUNCHER 1 >/dev/null 2>&1
sleep 30
n=0
while [ $n -lt 3 ]; do
 sleep 5
 if dumpsys activity activities | grep -m1 ResumedActivity | grep -q "$G/"; then n=0; else n=$((n+1)); fi
done
sh $R; rm $R
am start -a android.intent.action.MAIN -c android.intent.category.HOME >/dev/null
"#;
        s
    }
}

