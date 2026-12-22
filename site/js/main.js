/* MyBoost landing page: меню, витрина разделов и данные последнего релиза с GitHub */
(function () {
  'use strict';

  var REPO = 'sakotta2007-cyber/MyBoost';
  var API_LATEST = 'https://api.github.com/repos/' + REPO + '/releases/latest';
  var RELEASES_URL = 'https://github.com/' + REPO + '/releases';

  // Запасные данные на случай, если GitHub API недоступен (лимит запросов, офлайн).
  var FALLBACK = {
    version: '0.1.0',
    tag: 'v0.1.0',
    publishedAt: '2026-12-22T17:17:50Z',
    size: 14237184,
    downloadUrl: RELEASES_URL + '/download/v0.1.0/MyBoost.exe',
    sha256: '02e3a20a67307647760566b80ad46f5733d0a4c391ffcbf98008ff34589e5b83',
    notes: 'Первый публичный релиз MyBoost: 83 твика оптимизации, диспетчер процессов и служб, очистка по 22 категориям, выпиливание приложений и встроенный обновлятор.'
  };

  /* ---------- утилиты ---------- */

  function $(selector, root) {
    return (root || document).querySelector(selector);
  }

  function $$(selector, root) {
    return Array.prototype.slice.call((root || document).querySelectorAll(selector));
  }

  function formatSize(bytes) {
    var n = Number(bytes) || 0;
    if (n < 1024) return n + ' Б';
    if (n < 1024 * 1024) return (n / 1024).toFixed(1).replace('.', ',') + ' КБ';
    if (n < 1024 * 1024 * 1024) return (n / 1024 / 1024).toFixed(1).replace('.', ',') + ' МБ';
    return (n / 1024 / 1024 / 1024).toFixed(2).replace('.', ',') + ' ГБ';
  }

  function formatDate(iso) {
    var d = new Date(iso);
    if (isNaN(d.getTime())) return '';
    return d.toLocaleDateString('ru-RU', { day: 'numeric', month: 'long', year: 'numeric' }).replace(/\s*г\.$/, '');
  }

  function versionFromTag(tag) {
    var m = String(tag || '').match(/\d+(?:\.\d+)*/);
    return m ? m[0] : String(tag || '').replace(/^v/i, '');
  }

  function escapeHtml(text) {
    return String(text)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#39;');
  }

  function inlineMarkdown(text) {
    var s = escapeHtml(text);
    s = s.replace(/`([^`]+)`/g, '<code>$1</code>');
    s = s.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
    s = s.replace(/\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g, '<a href="$2" target="_blank" rel="noopener">$1</a>');
    return s;
  }

  // Простой и безопасный рендер Markdown из описания релиза.
  function renderNotes(markdown) {
    var lines = String(markdown || '').replace(/\r\n?/g, '\n').split('\n');
    var html = [];
    var inList = false;
    var paragraph = [];

    function flushParagraph() {
      if (paragraph.length) {
        html.push('<p>' + inlineMarkdown(paragraph.join(' ')) + '</p>');
        paragraph = [];
      }
    }
    function closeList() {
      if (inList) {
        html.push('</ul>');
        inList = false;
      }
    }

    lines.forEach(function (raw) {
      var line = raw.trim();
      if (!line || /^```/.test(line)) {
        flushParagraph();
        closeList();
        return;
      }
      var heading = line.match(/^#{1,4}\s+(.*)$/);
      if (heading) {
        flushParagraph();
        closeList();
        html.push('<h3>' + inlineMarkdown(heading[1]) + '</h3>');
        return;
      }
      var item = line.match(/^[-*]\s+(.*)$/);
      if (item) {
        flushParagraph();
        if (!inList) {
          html.push('<ul>');
          inList = true;
        }
        html.push('<li>' + inlineMarkdown(item[1]) + '</li>');
        return;
      }
      closeList();
      paragraph.push(line);
    });
    flushParagraph();
    closeList();
    return html.join('');
  }

  /* ---------- данные релиза ---------- */

  function applyRelease(release) {
    var version = release.version || versionFromTag(release.tag);
    $$('[data-version]').forEach(function (el) { el.textContent = 'v' + version; });
    $$('[data-version-short]').forEach(function (el) { el.textContent = version; });
    $$('[data-download-link]').forEach(function (el) { el.href = release.downloadUrl; });
    $$('[data-size]').forEach(function (el) { el.textContent = formatSize(release.size); });
    $$('[data-release-date]').forEach(function (el) {
      var date = formatDate(release.publishedAt);
      if (date) el.textContent = date;
    });
    var sha = $('#sha256');
    if (sha && release.sha256) sha.textContent = release.sha256;
    var notes = $('#release-notes');
    if (notes && release.notes) notes.innerHTML = renderNotes(release.notes);
    document.title = 'MyBoost ' + version + ' — панель управления и оптимизации Windows';
  }

  function loadLatestRelease() {
    if (!('fetch' in window)) return;
    fetch(API_LATEST, { headers: { Accept: 'application/vnd.github+json' } })
      .then(function (res) {
        if (!res.ok) throw new Error('GitHub API ' + res.status);
        return res.json();
      })
      .then(function (data) {
        if (!data || !data.tag_name) return;
        var assets = Array.isArray(data.assets) ? data.assets : [];
        var asset = assets.filter(function (a) { return a.name === 'MyBoost.exe'; })[0] ||
          assets.filter(function (a) { return /\.exe$/i.test(a.name || ''); })[0];
        if (!asset || !asset.browser_download_url) return;
        var digest = typeof asset.digest === 'string' ? asset.digest.replace(/^sha256:/i, '') : '';
        applyRelease({
          version: versionFromTag(data.tag_name),
          tag: data.tag_name,
          publishedAt: data.published_at,
          size: asset.size,
          downloadUrl: asset.browser_download_url,
          sha256: /^[a-f0-9]{64}$/i.test(digest) ? digest : FALLBACK.sha256,
          notes: data.body || FALLBACK.notes
        });
        var status = $('#release-status');
        if (status) status.textContent = 'актуально';
      })
      .catch(function () {
        // Оставляем запасные данные — страница продолжает работать.
      });
  }

  /* ---------- витрина разделов ---------- */

  var SHOWCASE = {
    optimization: {
      title: 'Оптимизация',
      text: 'Выбирайте нужные твики и применяйте их одной кнопкой. Карточки показывают текущее состояние, а перед применением создаётся точка восстановления Windows.',
      image: 'assets/screens/optimization.png',
      alt: 'Раздел «Оптимизация» в MyBoost: категории твиков и переключатели',
      bullets: [
        '4 категории и 83 твика',
        'Свёрнутые карточки с понятными описаниями',
        'Очередь изменений: «Будет применено» до нажатия «Применить»',
        'Кнопки принудительного включения и отключения'
      ]
    },
    dispatcher: {
      title: 'Диспетчер',
      text: 'Процессы, службы и автозагрузка в одной вкладке. Следите за нагрузкой в реальном времени и управляйте тем, что запускается вместе с Windows.',
      image: 'assets/screens/dispatcher.png',
      alt: 'Раздел «Диспетчер» в MyBoost: список процессов с PID, памятью, ЦП и путями',
      bullets: [
        'Все процессы с поиском и обновлением каждые 2 секунды',
        'Завершение процессов с подтверждением',
        'Службы Windows: запуск, остановка, тип запуска',
        'Автозагрузка: реестр, папки, задачи планировщика и службы'
      ]
    },
    tools: {
      title: 'Инструменты',
      text: 'Очищайте систему от мусора по категориям или «выпиливайте» лишние приложения вместе с остатками — папками, ярлыками, ключами реестра, службами и задачами.',
      image: 'assets/screens/tools.png',
      alt: 'Раздел «Инструменты» в MyBoost: очистка мусора по категориям',
      bullets: [
        '22 категории очистки с подсчётом размера',
        'Очистка карточки, группы или всё сразу',
        'Win32 и UWP-приложения в одном списке',
        'Подробный отчёт после выпиливания'
      ]
    },
    home: {
      title: 'Главная',
      text: 'Состояние компьютера с первого взгляда: загрузка процессора и памяти, свободное место на диске, индекс оптимизации и быстрая очистка в один клик.',
      image: 'assets/screens/home.png',
      alt: 'Главная страница MyBoost: карточки ЦП, ОЗУ и диска, индекс оптимизации',
      bullets: [
        'Карточки ЦП, ОЗУ, диска и системы',
        'Спарклайны нагрузки и Donut Chart индекса оптимизации',
        'Сводка состояния системы и план питания',
        'Быстрая очистка TEMP, D3DSCache и NVIDIA DXCache'
      ]
    }
  };

  function initShowcase() {
    var tabs = $$('.showcase-tab');
    var img = $('#showcase-img');
    var title = $('#showcase-title');
    var text = $('#showcase-text');
    var list = $('#showcase-list');
    var info = $('.showcase-info');
    var shot = $('.showcase-shot');
    if (!tabs.length || !img || !title || !text || !list) return;

    Object.keys(SHOWCASE).forEach(function (key) {
      var preload = new Image();
      preload.src = SHOWCASE[key].image;
    });

    tabs.forEach(function (tab) {
      tab.addEventListener('click', function () {
        var key = tab.getAttribute('data-tab');
        var data = SHOWCASE[key];
        if (!data) return;
        tabs.forEach(function (t) {
          var active = t === tab;
          t.classList.toggle('is-active', active);
          t.setAttribute('aria-selected', active ? 'true' : 'false');
        });
        img.src = data.image;
        img.alt = data.alt;
        title.textContent = data.title;
        text.textContent = data.text;
        list.innerHTML = data.bullets.map(function (b) { return '<li>' + escapeHtml(b) + '</li>'; }).join('');
        [info, shot].forEach(function (el) {
          if (!el) return;
          el.classList.remove('is-switching');
          void el.offsetWidth;
          el.classList.add('is-switching');
        });
      });
    });
  }

  /* ---------- мобильное меню и шапка ---------- */

  function initHeader() {
    var header = $('#site-header');
    var nav = $('#nav');
    var toggle = $('#menu-toggle');

    function setMenu(open) {
      if (!nav || !toggle) return;
      nav.classList.toggle('is-open', open);
      toggle.setAttribute('aria-expanded', open ? 'true' : 'false');
      toggle.setAttribute('aria-label', open ? 'Закрыть меню' : 'Открыть меню');
    }

    if (toggle && nav) {
      toggle.addEventListener('click', function (e) {
        e.stopPropagation();
        setMenu(!nav.classList.contains('is-open'));
      });
      nav.addEventListener('click', function (e) {
        if (e.target && e.target.tagName === 'A') setMenu(false);
      });
      document.addEventListener('click', function (e) {
        if (!nav.classList.contains('is-open')) return;
        if (!nav.contains(e.target) && e.target !== toggle) setMenu(false);
      });
      document.addEventListener('keydown', function (e) {
        if (e.key === 'Escape') setMenu(false);
      });
    }

    function onScroll() {
      if (header) header.classList.toggle('scrolled', window.scrollY > 8);
    }
    window.addEventListener('scroll', onScroll, { passive: true });
    onScroll();
  }

  /* ---------- копирование SHA ---------- */

  function initCopy() {
    var btn = $('#copy-sha');
    var code = $('#sha256');
    if (!btn || !code) return;

    function markCopied() {
      btn.classList.add('is-copied');
      btn.setAttribute('title', 'Скопировано');
      setTimeout(function () {
        btn.classList.remove('is-copied');
        btn.setAttribute('title', 'Скопировать');
      }, 1600);
    }

    btn.addEventListener('click', function () {
      var value = code.textContent.trim();
      if (navigator.clipboard && navigator.clipboard.writeText) {
        navigator.clipboard.writeText(value).then(markCopied, fallbackCopy);
      } else {
        fallbackCopy();
      }

      function fallbackCopy() {
        var area = document.createElement('textarea');
        area.value = value;
        area.setAttribute('readonly', '');
        area.style.position = 'fixed';
        area.style.opacity = '0';
        document.body.appendChild(area);
        area.select();
        try { document.execCommand('copy'); markCopied(); } catch (e) { /* ignore */ }
        document.body.removeChild(area);
      }
    });
  }

  /* ---------- запуск ---------- */

  function init() {
    applyRelease(FALLBACK);
    loadLatestRelease();
    initShowcase();
    initHeader();
    initCopy();
    var year = $('#year');
    if (year) year.textContent = String(new Date().getFullYear());
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init);
  } else {
    init();
  }
})();
