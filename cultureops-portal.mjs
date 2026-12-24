const STORAGE_KEY = "cultureops.portal.locale";

const translations = Object.freeze({
  fr: Object.freeze({
    label: "LANGUE",
    eyebrow: "ENVIRONNEMENTS DE TRAVAIL · RUST FIRST",
    titlePrefix: "Le vivant,",
    titleAccent: "en opérations.",
    lead: "CultureOps Next rassemble les outils de suivi, de traçabilité et d'analyse de BA Labs dans des espaces spécialisés. Chaque environnement évolue indépendamment, sur une base technique commune.",
    navLabel: "Environnements CultureOps",
    choose: "SÉLECTIONNER UN ENVIRONNEMENT",
    greenLabel: "AGRONOMIE & ENVIRONNEMENT",
    greenTitle: "GreenTech",
    greenDesc: "Suivi des parcelles, cultures, substrats, paramètres environnementaux et observations de terrain.",
    open: "Ouvrir l'espace",
    mycoLabel: "MYCOLOGIE & CULTURES FONGIQUES",
    mycoTitle: "Mycology",
    mycoDesc: "Souches, lignées, générations, transferts, lots de production et fructification.",
    mycoOpen: "Ouvrir l’espace",
    labLabel: "RECHERCHE & LABORATOIRE",
    labTitle: "Laboratory",
    labDesc: "Protocoles, milieux, mesures, expériences, équipements et résultats analytiques.",
    status: "Ouvrir l’espace",
    footer: "ARCHITECTURE MODULAIRE · RUST FIRST"
  }),
  en: Object.freeze({
    label: "LANGUAGE",
    eyebrow: "WORKSPACES · RUST FIRST",
    titlePrefix: "Living systems,",
    titleAccent: "in operation.",
    lead: "CultureOps Next brings BA Labs monitoring, traceability and analysis tools into specialised workspaces. Each environment evolves independently on a shared technical foundation.",
    navLabel: "CultureOps workspaces",
    choose: "SELECT A WORKSPACE",
    greenLabel: "AGRONOMY & ENVIRONMENT",
    greenTitle: "GreenTech",
    greenDesc: "Track fields, crops, substrates, environmental parameters and field observations.",
    open: "Open workspace",
    mycoLabel: "MYCOLOGY & FUNGAL CULTURES",
    mycoTitle: "Mycology",
    mycoDesc: "Strains, lineages, generations, transfers, production batches and fruiting.",
    mycoOpen: "Open workspace",
    labLabel: "RESEARCH & LABORATORY",
    labTitle: "Laboratory",
    labDesc: "Protocols, media, measurements, experiments, equipment and analytical results.",
    status: "Open workspace",
    footer: "MODULAR ARCHITECTURE · RUST FIRST"
  }),
  pt: Object.freeze({
    label: "IDIOMA",
    eyebrow: "AMBIENTES DE TRABALHO · RUST FIRST",
    titlePrefix: "Sistemas vivos,",
    titleAccent: "em operação.",
    lead: "O CultureOps Next reúne as ferramentas de monitorização, rastreabilidade e análise da BA Labs em espaços especializados. Cada ambiente evolui de forma independente sobre uma base técnica comum.",
    navLabel: "Ambientes CultureOps",
    choose: "SELECIONAR UM AMBIENTE",
    greenLabel: "AGRONOMIA E AMBIENTE",
    greenTitle: "GreenTech",
    greenDesc: "Acompanhamento de parcelas, culturas, substratos, parâmetros ambientais e observações de campo.",
    open: "Abrir espaço",
    mycoLabel: "MICOLOGIA E CULTURAS FÚNGICAS",
    mycoTitle: "Mycology",
    mycoDesc: "Estirpes, linhagens, gerações, transferências, lotes de produção e frutificação.",
    mycoOpen: "Abrir espaço",
    labLabel: "INVESTIGAÇÃO E LABORATÓRIO",
    labTitle: "Laboratory",
    labDesc: "Protocolos, meios, medições, experiências, equipamentos e resultados analíticos.",
    status: "Abrir espaço",
    footer: "ARQUITETURA MODULAR · RUST FIRST"
  }),
  ar: Object.freeze({
    label: "اللغة",
    eyebrow: "مساحات العمل · RUST FIRST",
    titlePrefix: "الأنظمة الحية،",
    titleAccent: "قيد التشغيل.",
    lead: "يجمع CultureOps Next أدوات المتابعة والتتبّع والتحليل الخاصة بـ BA Labs ضمن مساحات متخصصة. وتتطور كل مساحة بشكل مستقل على أساس تقني مشترك.",
    navLabel: "مساحات عمل CultureOps",
    choose: "اختر مساحة العمل",
    greenLabel: "الزراعة والبيئة",
    greenTitle: "GreenTech",
    greenDesc: "متابعة الحقول والمحاصيل والركائز والمعايير البيئية والملاحظات الميدانية.",
    open: "فتح المساحة",
    mycoLabel: "علم الفطريات وزراعاته",
    mycoTitle: "Mycology",
    mycoDesc: "السلالات والأجيال وعمليات النقل ودفعات الإنتاج والإثمار.",
    mycoOpen: "فتح المساحة",
    labLabel: "البحث والمختبر",
    labTitle: "Laboratory",
    labDesc: "البروتوكولات والأوساط والقياسات والتجارب والمعدات والنتائج التحليلية.",
    status: "فتح المساحة",
    footer: "بنية معيارية · RUST FIRST"
  })
});

const textBindings = Object.freeze({
  "language-label": "label",
  eyebrow: "eyebrow",
  lead: "lead",
  choose: "choose",
  "green-label": "greenLabel",
  "green-title": "greenTitle",
  "green-desc": "greenDesc",
  open: "open",
  "myco-label": "mycoLabel",
  "myco-title": "mycoTitle",
  "myco-desc": "mycoDesc",
  "myco-status": "mycoOpen",
  "lab-label": "labLabel",
  "lab-title": "labTitle",
  "lab-desc": "labDesc",
  "lab-status": "status",
  "footer-note": "footer"
});

const select = document.getElementById("language");

function applyLanguage(locale) {
  const messages = translations[locale] ?? translations.fr;
  const activeLocale = translations[locale] ? locale : "fr";

  document.documentElement.lang = activeLocale;
  document.documentElement.dir = activeLocale === "ar" ? "rtl" : "ltr";

  for (const [id, key] of Object.entries(textBindings)) {
    const node = document.getElementById(id);
    if (!node) throw new Error(`CultureOps portal is missing translation target: ${id}`);
    node.textContent = messages[key];
  }

  document.getElementById("title-prefix").textContent = messages.titlePrefix;
  document.getElementById("title-accent").textContent = messages.titleAccent;
  document.querySelector(".modules").setAttribute("aria-label", messages.navLabel);
  select.value = activeLocale;
  select.setAttribute("aria-label", messages.label);
}

function readSavedLocale() {
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    return translations[saved] ? saved : "fr";
  } catch {
    return "fr";
  }
}

function handleLanguageChange() {
  applyLanguage(select.value);
  try {
    localStorage.setItem(STORAGE_KEY, select.value);
  } catch {
    // The selected language still applies for this page view when storage is unavailable.
  }
}

select.addEventListener("change", handleLanguageChange);
applyLanguage(readSavedLocale());
