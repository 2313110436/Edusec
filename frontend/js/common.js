// Shared utilities for EduSec & Thinky

window.EduSec = (() => {
  function getQueryParam(name) {
    const params = new URLSearchParams(window.location.search);
    return params.get(name);
  }

  function escapeHtml(str) {
    if (str === null || str === undefined) return '';
    return String(str)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#39;');
  }

  function wsBaseUrl() {
    const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
    return `${proto}//${window.location.host}`;
  }

  function parseTopicGrade(topicId) {
    if (!topicId) return null;
    const m = /^G([1-5])T(\d+)$/i.exec(topicId.trim());
    return m ? { grade: Number(m[1]), number: Number(m[2]), id: `G${m[1]}T${m[2]}` } : null;
  }

  async function fetchTopicsCatalog() {
    const res = await fetch('/api/topics');
    if (!res.ok) throw new Error('No se pudo cargar el catálogo de temas.');
    return res.json();
  }

  function flattenTopics(catalog) {
    const list = [];
    for (const g of catalog.grades || []) {
      for (const t of g.topics || []) {
        list.push({
          ...t,
          grade: g.grade,
          grade_title: g.title,
        });
      }
    }
    return list;
  }

  function optionShape(index, type, optId) {
    if (type === 'true_false') {
      return optId === 'TRUE' ? '✓' : '✕';
    }
    const shapes = ['▲', '◆', '●', '■'];
    return shapes[index % shapes.length];
  }

  function optionColorClass(index, type, optId) {
    if (type === 'true_false') {
      return optId === 'TRUE' ? 'color-true' : 'color-false';
    }
    return `color-${index % 4}`;
  }

  function launchConfetti(containerEl) {
    const colors = ['#B65031', '#3B674C', '#C28624', '#30556E', '#E0A43E'];
    const wrap = document.createElement('div');
    wrap.style.cssText = 'position:fixed;inset:0;pointer-events:none;overflow:hidden;z-index:200;';
    for (let i = 0; i < 60; i++) {
      const p = document.createElement('span');
      const left = Math.random() * 100;
      const delay = Math.random() * 0.7;
      const dur = 2.2 + Math.random() * 1.6;
      const size = 7 + Math.random() * 7;
      const color = colors[i % colors.length];
      p.style.cssText = `
        position:absolute;top:-12px;left:${left}%;width:${size}px;height:${size * 1.4}px;
        background:${color};border-radius:2px;opacity:0.92;
        transform:rotate(${Math.random() * 360}deg);
        animation:confettiFall ${dur}s ease-in ${delay}s forwards;
      `;
      wrap.appendChild(p);
    }
    if (!document.getElementById('confetti-style')) {
      const st = document.createElement('style');
      st.id = 'confetti-style';
      st.textContent = `
        @keyframes confettiFall {
          0% { transform: translateY(0) rotate(0deg); opacity: 1; }
          100% { transform: translateY(105vh) rotate(540deg); opacity: 0; }
        }
      `;
      document.head.appendChild(st);
    }
    (containerEl || document.body).appendChild(wrap);
    setTimeout(() => wrap.remove(), 4200);
  }

  return {
    getQueryParam,
    escapeHtml,
    wsBaseUrl,
    parseTopicGrade,
    fetchTopicsCatalog,
    flattenTopics,
    optionShape,
    optionColorClass,
    launchConfetti,
  };
})();
