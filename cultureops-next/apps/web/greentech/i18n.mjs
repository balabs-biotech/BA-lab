const STORAGE_KEY = "cultureops.greentech.locale";
const SUPPORTED_LOCALES = Object.freeze(["fr", "en", "ar"]);

const MESSAGES = Object.freeze({
  fr: {
    "language.label": "Langue",
    "nav.caption": "ESPACE DE TRAVAIL",
    "nav.overview": "Vue d’ensemble",
    "nav.sites": "Mes exploitations",
    "nav.weather": "Météo & observations",
    "nav.satellite": "Images satellite",
    "nav.osint": "Veille",
    "nav.devices": "Mes capteurs",
    "nav.history": "Mon journal",
    "guide.kicker": "POUR BIEN COMMENCER",
    "guide.title": "Votre suivi en trois étapes",
    "guide.intro": "Pas besoin de connaissances informatiques ou satellitaires. Suivez simplement ces étapes.",
    "guide.step1.title": "1. Ajouter une exploitation",
    "guide.step1.body": "Donnez un nom à votre ferme, votre serre ou votre parcelle. Vous pourrez ajouter sa position ensuite.",
    "guide.step2.title": "2. Consulter la météo",
    "guide.step2.body": "Choisissez un site pour voir les températures, les pluies et les autres informations météo disponibles.",
    "guide.step3.title": "3. Observer la végétation",
    "guide.step3.body": "Consultez les images satellite pour repérer les changements de végétation au fil du temps.",
    "guide.note": "Les données météo par satellite donnent une tendance sur une zone : elles ne remplacent pas un thermomètre ou une mesure directement dans votre parcelle.",
    "overview.lead": "Un outil simple pour suivre vos exploitations, comprendre la météo et observer l’évolution de vos cultures. Les explications techniques restent accessibles, sans être nécessaires pour commencer.",
    "auth.title": "Connexion à l’espace GreenTech",
    "auth.email": "ADRESSE E-MAIL",
    "auth.password": "MOT DE PASSE",
    "auth.signin": "Se connecter"
  },
  en: {
    "language.label": "Language",
    "nav.caption": "WORKSPACE",
    "nav.overview": "Overview",
    "nav.sites": "My farms",
    "nav.weather": "Weather & observations",
    "nav.satellite": "Satellite images",
    "nav.osint": "Updates",
    "nav.devices": "My sensors",
    "nav.history": "My logbook",
    "guide.kicker": "GETTING STARTED",
    "guide.title": "Your work in three steps",
    "guide.intro": "No computer or satellite expertise needed. Just follow these steps.",
    "guide.step1.title": "1. Add a farm",
    "guide.step1.body": "Name your farm, greenhouse or field. You can add its location later.",
    "guide.step2.title": "2. Check the weather",
    "guide.step2.body": "Choose a site to see available temperature, rainfall and other weather information.",
    "guide.step3.title": "3. Observe vegetation",
    "guide.step3.body": "Browse satellite images to spot changes in vegetation over time.",
    "guide.note": "Satellite weather data shows broad trends. It does not replace a thermometer or a measurement taken in your own field.",
    "overview.lead": "A simple tool to follow your farms, understand the weather and observe how your crops change. Technical explanations are available, but you do not need them to get started.",
    "auth.title": "Sign in to GreenTech",
    "auth.email": "EMAIL ADDRESS",
    "auth.password": "PASSWORD",
    "auth.signin": "Sign in"
  },
  ar: {
    "language.label": "اللغة",
    "nav.caption": "مساحة العمل",
    "nav.overview": "نظرة عامة",
    "nav.sites": "مزارعي",
    "nav.weather": "الطقس والملاحظات",
    "nav.satellite": "صور الأقمار الصناعية",
    "nav.osint": "المستجدات",
    "nav.devices": "أجهزتي",
    "nav.history": "سجلي",
    "guide.kicker": "للبدء بسهولة",
    "guide.title": "متابعة عملك في ثلاث خطوات",
    "guide.intro": "لا تحتاج إلى خبرة في الحاسوب أو الأقمار الصناعية. اتبع هذه الخطوات فقط.",
    "guide.step1.title": "١. أضف مزرعتك",
    "guide.step1.body": "أدخل اسم المزرعة أو البيت البلاستيكي أو القطعة الزراعية. يمكنك إضافة الموقع لاحقاً.",
    "guide.step2.title": "٢. اطّلع على الطقس",
    "guide.step2.body": "اختر موقعاً للاطلاع على درجات الحرارة والأمطار ومعلومات الطقس المتاحة.",
    "guide.step3.title": "٣. راقب الغطاء النباتي",
    "guide.step3.body": "شاهد صور الأقمار الصناعية لملاحظة تغير الغطاء النباتي مع مرور الوقت.",
    "guide.note": "تعطي بيانات الطقس المستخرجة من الأقمار الصناعية مؤشرات عامة عن المنطقة، ولا تعوّض القياس المباشر داخل أرضك.",
    "overview.lead": "أداة بسيطة لمتابعة مزارعك وفهم الطقس وملاحظة تطور المحاصيل. الشروحات التقنية متاحة عند الحاجة، لكنها ليست ضرورية للبدء.",
    "auth.title": "تسجيل الدخول إلى GreenTech",
    "auth.email": "البريد الإلكتروني",
    "auth.password": "كلمة المرور",
    "auth.signin": "تسجيل الدخول"
  }
});

function detectLocale(language) {
  const candidate = String(language || "").toLowerCase().split("-")[0];
  return SUPPORTED_LOCALES.includes(candidate) ? candidate : "fr";
}

export function createGreenTechI18n({ documentRef = document, storage = globalThis.localStorage, navigatorLanguage = globalThis.navigator?.language } = {}) {
  let locale = "fr";
  try {
    const saved = storage?.getItem(STORAGE_KEY);
    locale = SUPPORTED_LOCALES.includes(saved) ? saved : detectLocale(navigatorLanguage);
  } catch {
    locale = detectLocale(navigatorLanguage);
  }

  function translate(key) {
    return MESSAGES[locale]?.[key] ?? MESSAGES.fr[key] ?? key;
  }

  function apply() {
    documentRef.documentElement.lang = locale;
    documentRef.documentElement.dir = locale === "ar" ? "rtl" : "ltr";
    for (const node of documentRef.querySelectorAll("[data-i18n]")) {
      const value = translate(node.dataset.i18n);
      if (value !== node.dataset.i18n) node.textContent = value;
    }
    for (const node of documentRef.querySelectorAll("[data-i18n-aria]")) {
      node.setAttribute("aria-label", translate(node.dataset.i18nAria));
    }
    const selector = documentRef.querySelector("#language-select");
    if (selector) selector.value = locale;
  }

  function setLocale(nextLocale) {
    if (!SUPPORTED_LOCALES.includes(nextLocale)) return false;
    locale = nextLocale;
    try { storage?.setItem(STORAGE_KEY, locale); } catch { /* language still changes for this session */ }
    apply();
    return true;
  }

  apply();
  const selector = documentRef.querySelector("#language-select");
  selector?.addEventListener("change", () => setLocale(selector.value));

  return Object.freeze({ get locale() { return locale; }, t: translate, setLocale, supportedLocales: SUPPORTED_LOCALES });
}
