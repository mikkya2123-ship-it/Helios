export function drawStars() {
  const canvas = document.getElementById('stars');
  if (!canvas) return;
  const ctx = canvas.getContext('2d');
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const draw = () => {
    const w = window.innerWidth;
    const h = window.innerHeight;
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    // Deterministic field: same sky every launch.
    let seed = 20261221;
    const rand = () => {
      seed = (seed * 1664525 + 1013904223) >>> 0;
      return seed / 4294967296;
    };
    const count = Math.round((w * h) / 11000);
    for (let i = 0; i < count; i++) {
      const x = rand() * w;
      const y = rand() * h;
      // Keep the main work area calmer; cluster slightly toward the cosmic side.
      const bias = x / w;
      if (bias < 0.55 && rand() < 0.45) continue;
      const r = rand() < 0.86 ? 0.35 + rand() * 0.65 : 0.9 + rand() * 0.85;
      const a = 0.1 + rand() * 0.5;
      ctx.beginPath();
      ctx.fillStyle = `rgba(244,242,236,${a.toFixed(3)})`;
      ctx.arc(x, y, r, 0, Math.PI * 2);
      ctx.fill();
      if (r > 1.25) {
        ctx.strokeStyle = `rgba(244,242,236,${(a * 0.4).toFixed(3)})`;
        ctx.lineWidth = 0.7;
        ctx.beginPath();
        ctx.moveTo(x - 4, y);
        ctx.lineTo(x + 4, y);
        ctx.moveTo(x, y - 4);
        ctx.lineTo(x, y + 4);
        ctx.stroke();
      }
    }
  };
  draw();
  let resizeTimer = 0;
  window.addEventListener('resize', () => {
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(draw, 160);
  });

  let raf = 0;
  window.addEventListener(
    'pointermove',
    (e) => {
      if (document.body.classList.contains('reduce-motion')) return;
      if (raf) return;
      raf = requestAnimationFrame(() => {
        raf = 0;
        const nx = (e.clientX / window.innerWidth - 0.5) * -12;
        const ny = (e.clientY / window.innerHeight - 0.5) * -8;
        canvas.style.setProperty('--px', `${nx.toFixed(1)}px`);
        canvas.style.setProperty('--py', `${ny.toFixed(1)}px`);
      });
    },
    { passive: true }
  );
}
