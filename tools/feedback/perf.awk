# perf.awk - reads a performance log (world/worldvk/src/perf.rs) for `report.sh perf`: the slow seconds beside the usual ones, a line a stage, and when
# they were. A second is slow when its mean frame took over 1.5 times the median second's, and over 20 ms. Times are in ms.
function num(v) { return v ~ /^-?[0-9]+([.][0-9]+)?$/ ? v + 0 : 0 }
function row(name, key, unit,   a, b) {
  if (!(key in seen)) return
  a = usualn ? sum[0, key] / usualn / unit : 0; b = slown ? sum[1, key] / slown / unit : 0
  if (slown) printf "  %-32s %8.1f %8.1f %+8.1f\n", name, a, b, b - a
  else printf "  %-32s %8.1f\n", name, a
}
/^s / {
  n++
  for (i = 2; i <= NF; i++) { k = index($i, "="); if (k) { key = substr($i, 1, k - 1); v[n, key] = num(substr($i, k + 1)); seen[key] = 1 } }
  ms[n] = v[n, "ms"]
}
END {
  if (!n) { print "no whole second in it"; exit }
  for (i = 1; i <= n; i++) s[i] = ms[i]
  for (i = 2; i <= n; i++) { x = s[i]; for (j = i - 1; j > 0 && s[j] > x; j--) s[j + 1] = s[j]; s[j + 1] = x }
  mid = s[int((n + 1) / 2)]; limit = 1.5 * mid; if (limit < 20) limit = 20
  slown = 0; usualn = 0
  for (i = 1; i <= n; i++) {
    slow[i] = ms[i] > limit ? 1 : 0; if (slow[i]) slown++; else usualn++
    for (key in seen) sum[slow[i], key] += v[i, key]
  }
  printf "%d seconds, %d of them slow (over %.1f ms a frame; the median second %.1f ms, %.0f fps)\n\n", n, slown, limit, mid, (mid > 0 ? 1000 / mid : 0)
  if (slown) printf "  %-32s %8s %8s %8s\n", "ms a frame", "usual", "slow", "more"
  else printf "  %-32s %8s\n", "ms a frame", "usual"
  row("frame", "ms", 1)
  row("game", "game", 1000); row("simulation", "sim", 1000); row("building chunks", "stream", 1000); row("uploading", "upload", 1000)
  row("recording the picture", "record", 1000); row("overlay", "hud", 1000); row("waiting for the last frame", "wait", 1000)
  row("waiting for the display", "acquire", 1000); row("submitting", "submit", 1000); row("presenting", "present", 1000)
  if ("gpu" in seen) {
    print "  the GPU, for this game:"
    row("  all", "gpu", 1000); row("  shadows", "g.shadows", 1000); row("  uploads, clouds at half size", "g.prepare", 1000)
    row("  scene", "g.scene", 1000); row("  clouds, see-through", "g.clouds", 1000); row("  after-effects, overlay", "g.post", 1000)
  } else print "  (the GPU was not measured)"
  if ("machine" in seen) { print "  processors, % of the machine:"; row("  everything", "machine", 1); row("  this game", "own", 1) }
  print "  the picture:"
  row("  million triangles", "triangles", 1000000); row("  chunks built a second", "built", 1); row("  distant tiles built a second", "tiles", 1)
  if (!slown && !all) exit
  print "\nfrom      to         fps  worst ms  GPU ms  machine %  game %   hour  x y"
  for (i = 1; i <= n; i++) {
    if (!all && !slow[i]) continue
    a = i; f = t = w = g = m = o = c = 0
    # slow seconds that follow each other are one line
    while (i <= n && (all ? i == a : slow[i])) {
      f += v[i, "n"]; t += v[i, "n"] * ms[i]; if (v[i, "worst"] > w) w = v[i, "worst"]
      g += v[i, "gpu"]; m += v[i, "machine"]; o += v[i, "own"]; c++; i++
    }
    i--
    h = v[a, "hour"]
    printf "%s  %s  %4.0f  %8.1f  %6.1f  %9.0f  %6.0f  %02d:%02d  %d %d\n", strftime("%H:%M:%S", v[a, "clock"]), strftime("%H:%M:%S", v[i, "clock"]), (t > 0 ? 1000 * f / t : 0), w, g / c / 1000, m / c, o / c, int(h), int((h - int(h)) * 60), v[a, "x"], v[a, "y"]
  }
}
