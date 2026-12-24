import assert from "node:assert/strict";
import { createGreenTechI18n } from "../apps/web/greentech/i18n.mjs";

function harness(savedLocale = null, navigatorLanguage = "fr-FR") {
  const values = new Map();
  const selector = {
    value: "",
    listener: null,
    addEventListener(type, listener) { if (type === "change") this.listener = listener; },
  };
  const ariaNodes = [
    { dataset: { i18nAria: "language.selectAriaLabel" }, attributes: {} , setAttribute(name, value) { this.attributes[name] = value; } },
  ];
  const nodes = [
    { dataset: { i18n: "nav.sites" }, textContent: "" },
    { dataset: { i18n: "guide.title" }, textContent: "" },
    { dataset: { i18n: "guide.intro" }, textContent: "" },
  ];
  const documentRef = {
    documentElement: { lang: "", dir: "" },
    querySelectorAll(query) {
      if (query === "[data-i18n]") return nodes;
      if (query === "[data-i18n-aria]") return ariaNodes;
      return [];
    },
    querySelector(query) { return query === "#language-select" ? selector : null; },
  };
  const storage = {
    getItem(key) { return savedLocale ?? values.get(key) ?? null; },
    setItem(key, value) { values.set(key, value); },
  };
  return { documentRef, storage, selector, nodes, ariaNodes, values, locale: navigatorLanguage };
}

const first = harness();
const i18n = createGreenTechI18n({
  documentRef: first.documentRef, storage: first.storage, navigatorLanguage: first.locale,
});
assert.equal(i18n.locale, "fr", "French is the default for unsupported browser languages");
assert.equal(first.nodes[0].textContent, "Exploitations", "French navigation text is applied on startup");
assert.equal(first.selector.value, "fr", "the selector reflects the active locale");
assert.equal(first.ariaNodes[0].attributes["aria-label"], "Choisir la langue", "the language selector has a French accessible name");
assert.equal(i18n.t("a11y.skipToContent"), "Aller au contenu principal", "the skip link has a French label");
assert.equal(i18n.t("nav.overview"), "Accueil", "French primary navigation names the home destination");
assert.equal(i18n.t("nav.sites"), "Exploitations", "French primary navigation names farms");
assert.equal(i18n.t("nav.weather"), "Climat", "French primary navigation names climate");
assert.equal(i18n.t("nav.satellite"), "Végétation", "French primary navigation names vegetation");


assert.equal(i18n.setLocale("en"), true, "English can be selected");
assert.equal(first.documentRef.documentElement.lang, "en", "the document language follows the selection");
assert.equal(first.documentRef.documentElement.dir, "ltr", "English uses left-to-right layout");
assert.equal(first.ariaNodes[0].attributes["aria-label"], "Choose language", "the language selector has an English accessible name");
assert.equal(i18n.t("a11y.skipToContent"), "Skip to main content", "the skip link has an English label");
assert.equal(first.nodes[0].textContent, "Farms", "navigation text changes to English");
assert.equal(i18n.t("nav.overview"), "Home", "English primary navigation names the home destination");
assert.equal(i18n.t("nav.sites"), "Farms", "English primary navigation names farms");
assert.equal(i18n.t("nav.weather"), "Climate", "English primary navigation names climate");
assert.equal(i18n.t("nav.satellite"), "Vegetation", "English primary navigation names vegetation");

assert.equal(first.values.get("cultureops.greentech.locale"), "en", "the selected language is persisted");

assert.equal(i18n.setLocale("ar"), true, "Arabic can be selected");
assert.equal(first.documentRef.documentElement.lang, "ar", "Arabic language metadata is applied");
assert.equal(first.documentRef.documentElement.dir, "rtl", "Arabic enables right-to-left layout");
assert.equal(first.ariaNodes[0].attributes["aria-label"], "اختيار اللغة", "the language selector has an Arabic accessible name");
assert.equal(i18n.t("a11y.skipToContent"), "انتقل إلى المحتوى الرئيسي", "the skip link has an Arabic label");
assert.equal(i18n.t("nav.overview"), "الرئيسية", "Arabic primary navigation names the home destination");
assert.equal(i18n.t("nav.sites"), "الاستغلاليات", "Arabic primary navigation names farms");
assert.equal(i18n.t("nav.weather"), "المناخ", "Arabic primary navigation names climate");
assert.equal(i18n.t("nav.satellite"), "الغطاء النباتي", "Arabic primary navigation names vegetation");

assert.equal(first.nodes[1].textContent, "متابعة عملك في ثلاث خطوات", "Arabic onboarding is applied");
assert.equal(i18n.setLocale("de"), false, "unsupported languages are rejected");

const restored = harness("ar");
const restoredI18n = createGreenTechI18n({
  documentRef: restored.documentRef, storage: restored.storage, navigatorLanguage: restored.locale,
});
assert.equal(restoredI18n.locale, "ar", "a saved language is restored");
assert.equal(restored.selector.value, "ar", "the selector reflects the restored language");

i18n.setLocale("fr");
assert.equal(i18n.t("sites.loading"), "Chargement des exploitations…", "dynamic site loading has a French translation");
i18n.setLocale("en");
assert.equal(i18n.t("weather.loading"), "Checking weather data and refreshing NASA POWER…", "dynamic weather loading has an English translation");
i18n.setLocale("ar");
assert.equal(i18n.t("satellite.empty"), "لا توجد صور تطابق هذه الفترة وحدّ الغطاء السحابي.", "dynamic empty states have an Arabic translation");
i18n.setLocale("fr");
assert.equal(i18n.t("site.saved", { name: "Ferme test" }), "Ferme test : exploitation enregistrée.", "dynamic messages interpolate safe values");
assert.equal(i18n.t("site.chooseWeather"), "Voir la météo", "site actions are translated");
assert.equal(i18n.t("weather.table.date"), "DATE", "weather table headings are translated");
assert.equal(i18n.t("weather.variable.air_temperature_mean"), "Température moyenne de l’air", "weather variable names are translated");
assert.equal(i18n.t("ndvi.validPixels", { value: "98 %" }), "Pixels valides : 98 %", "NDVI statistics are translated");
i18n.setLocale("fr");
assert.equal(i18n.t("assistant.copyPrompt"), "Copier le prompt", "assistant prompt action is translated into French");
i18n.setLocale("en");
assert.equal(i18n.t("assistant.copyPrompt"), "Copy the prompt", "assistant prompt action is translated into English");
i18n.setLocale("ar");
assert.equal(i18n.t("assistant.copyPrompt"), "نسخ التعليمات", "assistant prompt action is translated into Arabic");


i18n.setLocale("fr");
assert.equal(i18n.t("assistant.referenceUnknown", { code: "FIELD-404" }), "Site introuvable pour cette note de terrain : FIELD-404", "unknown site references are localized in French");
assert.equal(i18n.t("assistant.referenceCollision", { code: "FIELD-01" }), "Code de site déjà utilisé par un autre site : FIELD-01", "site code collisions are localized in French");
i18n.setLocale("en");
assert.equal(i18n.t("assistant.referenceUnknown", { code: "FIELD-404" }), "No site found for this field note: FIELD-404", "unknown site references are localized in English");
assert.equal(i18n.t("assistant.referenceCollision", { code: "FIELD-01" }), "Site code is already used by a different site: FIELD-01", "site code collisions are localized in English");
i18n.setLocale("ar");
assert.equal(i18n.t("assistant.referenceUnknown", { code: "FIELD-404" }), "لم يتم العثور على موقع لهذه الملاحظة الميدانية: FIELD-404", "unknown site references are localized in Arabic");
assert.equal(i18n.t("assistant.referenceCollision", { code: "FIELD-01" }), "رمز الموقع مستخدم بالفعل لموقع آخر: FIELD-01", "site code collisions are localized in Arabic");

console.log("GreenTech locale selection, dynamic messages, interpolation, persistence and RTL behavior verified.");
