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
    "auth.signin": "Se connecter",
    "auth.checking": "Vérification de votre session…",
    "auth.signingIn": "Connexion en cours…",
    "auth.signingOut": "Fermeture de la session…",
    "auth.signedOut": "Connectez-vous pour accéder à votre espace GreenTech.",
    "auth.authenticated": "Session vérifiée. Accès GreenTech autorisé.",
    "auth.error": "Le service d’identité est momentanément indisponible. Réessayez.",
    "auth.account": "Compte vérifié · organisation autorisée",
    "sites.loading": "Chargement des exploitations…",
    "sites.login": "Connectez-vous pour consulter les sites de votre organisation.",
    "sites.empty": "Aucune exploitation n’est encore enregistrée pour cette organisation.",
    "sites.loadError": "Registre indisponible. Vérifiez la connexion et les autorisations de votre compte.",
    "sites.count": "{{count}} exploitation(s) dans votre registre",
    "sites.noCoordinates": "Aucun site ne possède de coordonnées confirmées. Renseignez la latitude et la longitude pour activer la météo.",
    "sites.addFirst": "Enregistrez une exploitation pour commencer.",
    "site.saved": "{{name}} : exploitation enregistrée.",
    "site.saveError": "Enregistrement refusé. Vérifiez le code de l’exploitation et les droits de votre compte.",
    "coordinates.saving": "Enregistrement des coordonnées confirmées…",
    "coordinates.saved": "Coordonnées du site mises à jour et confirmées.",
    "coordinates.error": "Mise à jour refusée. Vérifiez les coordonnées et les droits de votre compte.",
    "weather.login": "Connexion requise.",
    "weather.loading": "Vérification des données météo et actualisation NASA POWER…",
    "weather.empty": "Aucune observation météo disponible pour cette période.",
    "weather.cache": "Données enregistrées disponibles : {{count}} observation(s). Actualisation impossible ; les données existantes sont affichées.",
    "weather.unavailable": "Le service météo est indisponible et aucune donnée enregistrée n’a été trouvée.",
    "weather.error": "Impossible de lire les observations. Vérifiez la session et les autorisations de votre compte.",
    "satellite.login": "Connexion requise.",
    "satellite.searching": "Recherche d’images satellite…",
    "satellite.count": "{{count}} image(s) trouvée(s) · couverture nuageuse maximale : {{cloud}} %.",
    "satellite.empty": "Aucune image ne correspond à cette période et à ce niveau de couverture nuageuse.",
    "satellite.select": "Site sélectionné. Lancez la recherche d’images.",
    "satellite.cloudUnknown": "Couverture nuageuse non renseignée",
    "satellite.open": "Ouvrir dans Copernicus",
    "satellite.ndvi": "Calculer l’indice de végétation pour cette date",
    "satellite.error": "Le catalogue d’images satellite est indisponible ou la période demandée n’est pas valide.",
    "ndvi.calculating": "Calcul de l’indice de végétation pour le {{date}}…",
    "ndvi.mean": "Indice moyen de végétation",
    "ndvi.calculated": "Aperçu calculé pour le {{date}}. La zone affichée donne un aperçu autour du site, pas une mesure de toute la parcelle.",
    "ndvi.error": "Impossible de calculer l’indice de végétation pour cette date.",
    "auth.session": "Session sécurisée",
    "auth.unavailable": "Service indisponible",
    "auth.required": "Connexion requise",
    "workspace.secure": "Espace GreenTech sécurisé",
    "workspace.login": "Connectez-vous pour charger les exploitations et les données environnementales autorisées par votre organisation.",
    "workspace.connected": "Espace GreenTech connecté",
    "workspace.loaded": "Les exploitations et les données environnementales de votre organisation sont chargées."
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
    "auth.signin": "Sign in",
    "auth.checking": "Checking your session…",
    "auth.signingIn": "Signing in…",
    "auth.signingOut": "Signing out…",
    "auth.signedOut": "Sign in to access your GreenTech workspace.",
    "auth.authenticated": "Session verified. GreenTech access granted.",
    "auth.error": "The identity service is temporarily unavailable. Please try again.",
    "auth.account": "Verified account · authorised organisation",
    "sites.loading": "Loading farms…",
    "sites.login": "Sign in to view your organisation’s farms.",
    "sites.empty": "No farm has been registered for this organisation yet.",
    "sites.loadError": "The farm register is unavailable. Check your connection and account permissions.",
    "sites.count": "{{count}} farm(s) in your register",
    "sites.noCoordinates": "No site has confirmed coordinates. Enter its latitude and longitude to enable weather data.",
    "sites.addFirst": "Add a farm to get started.",
    "site.saved": "{{name}}: farm saved.",
    "site.saveError": "Could not save the farm. Check its code and your account permissions.",
    "coordinates.saving": "Saving confirmed coordinates…",
    "coordinates.saved": "The site coordinates have been updated and confirmed.",
    "coordinates.error": "Update refused. Check the coordinates and your account permissions.",
    "weather.login": "Sign-in required.",
    "weather.loading": "Checking weather data and refreshing NASA POWER…",
    "weather.empty": "No weather observations are available for this period.",
    "weather.cache": "Saved data available: {{count}} observation(s). Refresh is unavailable; showing saved data.",
    "weather.unavailable": "The weather service is unavailable and no saved data was found.",
    "weather.error": "Could not read observations. Check your session and account permissions.",
    "satellite.login": "Sign-in required.",
    "satellite.searching": "Searching satellite images…",
    "satellite.count": "{{count}} image(s) found · maximum cloud cover: {{cloud}}%.",
    "satellite.empty": "No images match this period and cloud-cover limit.",
    "satellite.select": "Site selected. Start the image search.",
    "satellite.cloudUnknown": "Cloud cover not provided",
    "satellite.open": "Open in Copernicus",
    "satellite.ndvi": "Calculate vegetation index for this date",
    "satellite.error": "The satellite image catalogue is unavailable or the selected period is invalid.",
    "ndvi.calculating": "Calculating the vegetation index for {{date}}…",
    "ndvi.mean": "Average vegetation index",
    "ndvi.calculated": "Preview calculated for {{date}}. The image shows an area around the site, not a measurement of the entire field.",
    "ndvi.error": "Could not calculate the vegetation index for this date.",
    "auth.session": "Secure session",
    "auth.unavailable": "Service unavailable",
    "auth.required": "Sign-in required",
    "workspace.secure": "Secure GreenTech workspace",
    "workspace.login": "Sign in to load the farms and environmental data available to your organisation.",
    "workspace.connected": "GreenTech workspace connected",
    "workspace.loaded": "Your organisation’s farms and environmental data are loaded."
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
    "auth.signin": "تسجيل الدخول",
    "auth.checking": "جارٍ التحقق من جلستك…",
    "auth.signingIn": "جارٍ تسجيل الدخول…",
    "auth.signingOut": "جارٍ إنهاء الجلسة…",
    "auth.signedOut": "سجّل الدخول للوصول إلى مساحة GreenTech.",
    "auth.authenticated": "تم التحقق من الجلسة. تم السماح بالدخول إلى GreenTech.",
    "auth.error": "خدمة الهوية غير متاحة مؤقتاً. حاول مرة أخرى.",
    "auth.account": "حساب موثّق · مؤسسة مصرح بها",
    "sites.loading": "جارٍ تحميل المزارع…",
    "sites.login": "سجّل الدخول للاطلاع على مزارع مؤسستك.",
    "sites.empty": "لم يتم تسجيل أي مزرعة لهذه المؤسسة بعد.",
    "sites.loadError": "تعذّر الوصول إلى سجل المزارع. تحقق من الاتصال وصلاحيات حسابك.",
    "sites.count": "عدد المزارع في السجل: {{count}}",
    "sites.noCoordinates": "لا توجد إحداثيات مؤكدة لهذا الموقع. أدخل خط العرض وخط الطول لتفعيل بيانات الطقس.",
    "sites.addFirst": "أضف مزرعة للبدء.",
    "site.saved": "تم حفظ المزرعة: {{name}}.",
    "site.saveError": "تعذّر حفظ المزرعة. تحقق من رمزها وصلاحيات حسابك.",
    "coordinates.saving": "جارٍ حفظ الإحداثيات المؤكدة…",
    "coordinates.saved": "تم تحديث إحداثيات الموقع وتأكيدها.",
    "coordinates.error": "تم رفض التحديث. تحقق من الإحداثيات وصلاحيات حسابك.",
    "weather.login": "يرجى تسجيل الدخول.",
    "weather.loading": "جارٍ التحقق من بيانات الطقس وتحديث NASA POWER…",
    "weather.empty": "لا تتوفر ملاحظات جوية لهذه الفترة.",
    "weather.cache": "البيانات المحفوظة متاحة: {{count}} ملاحظة. تعذّر التحديث، ويتم عرض البيانات المحفوظة.",
    "weather.unavailable": "خدمة الطقس غير متاحة ولم يتم العثور على بيانات محفوظة.",
    "weather.error": "تعذّرت قراءة الملاحظات. تحقق من الجلسة وصلاحيات حسابك.",
    "satellite.login": "يرجى تسجيل الدخول.",
    "satellite.searching": "جارٍ البحث عن صور الأقمار الصناعية…",
    "satellite.count": "عدد الصور: {{count}} · الحد الأقصى للغطاء السحابي: {{cloud}}٪.",
    "satellite.empty": "لا توجد صور تطابق هذه الفترة وحدّ الغطاء السحابي.",
    "satellite.select": "تم اختيار الموقع. ابدأ البحث عن الصور.",
    "satellite.cloudUnknown": "نسبة الغيوم غير متوفرة",
    "satellite.open": "افتح في Copernicus",
    "satellite.ndvi": "احسب مؤشر الغطاء النباتي لهذا التاريخ",
    "satellite.error": "كتالوج صور الأقمار الصناعية غير متاح أو أن الفترة المحددة غير صالحة.",
    "ndvi.calculating": "جارٍ حساب مؤشر الغطاء النباتي بتاريخ {{date}}…",
    "ndvi.mean": "متوسط مؤشر الغطاء النباتي",
    "ndvi.calculated": "تم حساب المعاينة بتاريخ {{date}}. تعرض الصورة منطقة حول الموقع، ولا تمثل قياساً لكامل القطعة الزراعية.",
    "ndvi.error": "تعذّر حساب مؤشر الغطاء النباتي لهذا التاريخ.",
    "auth.session": "جلسة آمنة",
    "auth.unavailable": "الخدمة غير متاحة",
    "auth.required": "يرجى تسجيل الدخول",
    "workspace.secure": "مساحة GreenTech آمنة",
    "workspace.login": "سجّل الدخول لتحميل المزارع والبيانات البيئية المسموح بها لمؤسستك.",
    "workspace.connected": "مساحة GreenTech متصلة",
    "workspace.loaded": "تم تحميل مزارع مؤسستك والبيانات البيئية."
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

  function translate(key, values = {}) {
    const template = MESSAGES[locale]?.[key] ?? MESSAGES.fr[key] ?? key;
    return String(template).replace(/\{\{([a-zA-Z0-9_]+)\}\}/g, (match, name) =>
      Object.prototype.hasOwnProperty.call(values, name) ? String(values[name]) : match);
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
