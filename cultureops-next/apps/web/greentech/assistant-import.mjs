const SCHEMA = "cultureops.greentech.assistant-import";
const SITE_TYPES = new Set(["farm", "greenhouse", "plot", "monitoring", "other"]);
const MAX_SITES = 25;
const TEXT_LIMIT = 500;

const PROMPTS = Object.freeze({
  fr: `Tu aides une personne à décrire ses exploitations agricoles pour les enregistrer dans CultureOps GreenTech.
Échange avec elle en langage naturel, dans la langue qu’elle utilise. Pose des questions simples si une information indispensable manque. Ne demande pas de termes techniques si une formulation courante suffit.
Quand les informations sont suffisantes, réponds avec un seul objet JSON valide, sans Markdown, sans bloc de code et sans texte avant ou après.
Contrat obligatoire :
{
  "schema": "cultureops.greentech.assistant-import",
  "version": 1,
  "sites": [
    {
      "code": "identifiant court proposé, unique dans cette réponse",
      "name": "nom de la ferme, serre ou parcelle",
      "location_type": "farm | greenhouse | plot | monitoring | other",
      "latitude": null,
      "longitude": null,
      "crop": "culture si connue",
      "area_ha": null,
      "soil_type": "type de sol si connu",
      "irrigation": "mode d’irrigation si connu",
      "planting_date": "AAAA-MM-JJ si connue",
      "notes": "autres informations utiles"
    }
  ]
}
Règles : N’invente jamais une donnée. Mets null ou omets les champs inconnus. Ne déduis jamais des coordonnées depuis un nom de lieu ; si elles ne sont pas fournies explicitement, garde latitude et longitude à null. La latitude et la longitude doivent être toutes deux présentes ou toutes deux nulles. Les surfaces sont en hectares. Les dates utilisent AAAA-MM-JJ. Un code court peut être proposé à partir du nom, mais ne doit pas être présenté comme un identifiant officiel. Si plusieurs sites sont décrits, crée une entrée par site. Ne crée aucune observation météo ou mesure fictive.`,
  en: `You help a person describe their farms and growing sites for registration in CultureOps GreenTech.
Talk with them in natural language, using their language. Ask simple questions when essential information is missing. Avoid technical terms when everyday wording is enough.
When the information is sufficient, reply with exactly one valid JSON object, with no Markdown, no code fence, and no surrounding explanation.
Required contract:
{
  "schema": "cultureops.greentech.assistant-import",
  "version": 1,
  "sites": [
    {
      "code": "short identifier proposed, unique within this response",
      "name": "farm, greenhouse or plot name",
      "location_type": "farm | greenhouse | plot | monitoring | other",
      "latitude": null,
      "longitude": null,
      "crop": "crop if known",
      "area_ha": null,
      "soil_type": "soil type if known",
      "irrigation": "irrigation method if known",
      "planting_date": "YYYY-MM-DD if known",
      "notes": "other useful information"
    }
  ]
}
Rules: Never invent data. Use null or omit unknown fields. Never infer coordinates from a place name; unless explicitly provided, keep latitude and longitude null. Latitude and longitude must either both be present or both be null. Area is in hectares. Dates use YYYY-MM-DD. You may suggest a short code from the name, but never describe it as an official identifier. Create one entry per site when several are described. Do not create fictional weather observations or measurements.`,
  ar: `ساعد المستخدم على وصف مزارعه ومواقع الزراعة لتسجيلها في CultureOps GreenTech.
تحدث معه باللغة الطبيعية التي يستخدمها. اطرح أسئلة بسيطة عند نقص المعلومات الأساسية، وتجنب المصطلحات التقنية غير الضرورية.
عندما تصبح المعلومات كافية، أجب بكائن JSON صالح واحد فقط، دون Markdown أو كتلة برمجية أو شرح خارج JSON.
العقد المطلوب:
{
  "schema": "cultureops.greentech.assistant-import",
  "version": 1,
  "sites": [
    {
      "code": "رمز قصير مقترح وفريد ضمن هذه الإجابة",
      "name": "اسم المزرعة أو البيت البلاستيكي أو القطعة",
      "location_type": "farm | greenhouse | plot | monitoring | other",
      "latitude": null,
      "longitude": null,
      "crop": "المحصول إن كان معروفاً",
      "area_ha": null,
      "soil_type": "نوع التربة إن كان معروفاً",
      "irrigation": "طريقة الري إن كانت معروفة",
      "planting_date": "YYYY-MM-DD إن كان معروفاً",
      "notes": "معلومات مفيدة أخرى"
    }
  ]
}
القواعد: لا تختلق أي معلومة. استخدم null أو احذف الحقول غير المعروفة. لا تستنتج الإحداثيات من اسم المكان؛ إذا لم يقدّمها المستخدم صراحةً فاترك خط العرض وخط الطول بقيمة null. يجب تقديم الإحداثيين معاً أو تركهما null معاً. المساحة بالهكتار والتاريخ بصيغة YYYY-MM-DD. يمكن اقتراح رمز قصير من الاسم، لكن لا تقدمه على أنه رمز رسمي. أنشئ مدخلاً مستقلاً لكل موقع. لا تنشئ بيانات طقس أو قياسات وهمية.`
});

function cleanOptionalText(value, field) {
  if (value === undefined || value === null || value === "") return undefined;
  if (typeof value !== "string") throw new TypeError(`Le champ ${field} doit être du texte.`);
  const clean = value.trim();
  if (clean.length > TEXT_LIMIT || /[\u0000-\u001f\u007f]/.test(clean)) {
    throw new TypeError(`Le champ ${field} est invalide.`);
  }
  return clean || undefined;
}

export function buildGreenTechAssistantPrompt(locale = "fr") {
  return PROMPTS[locale] || PROMPTS.fr;
}

export function parseGreenTechAssistantImport(raw) {
  if (typeof raw !== "string" || !raw.trim()) throw new TypeError("Collez le JSON fourni par votre assistant.");
  if (raw.length > 128_000) throw new TypeError("Le JSON dépasse la taille maximale autorisée (128 Ko).");
  if (raw.length > 128_000) throw new TypeError("Le JSON dépasse la taille autorisée (128 ko).");
  let value;
  try { value = JSON.parse(raw); } catch { throw new TypeError("Le texte collé n’est pas un JSON valide."); }
  if (!value || typeof value !== "object" || Array.isArray(value) ||
      value.schema !== SCHEMA || value.version !== 1 || !Array.isArray(value.sites)) {
    throw new TypeError("Format non reconnu. Utilisez le modèle JSON GreenTech fourni dans l’application.");
  }
  if (value.sites.length < 1 || value.sites.length > MAX_SITES) {
    throw new TypeError(`Le JSON doit contenir entre 1 et ${MAX_SITES} sites.`);
  }
  const codes = new Set();
  const sites = value.sites.map((site, index) => {
    if (!site || typeof site !== "object" || Array.isArray(site)) {
      throw new TypeError(`Le site ${index + 1} est invalide.`);
    }
    const code = cleanOptionalText(site.code, "code");
    const name = cleanOptionalText(site.name, "name");
    const locationType = site.location_type ?? "farm";
    if (!code || !name || code.length > 80 || name.length > 160 || !SITE_TYPES.has(locationType)) {
      throw new TypeError(`Le site ${index + 1} doit avoir un code (80 caractères max), un nom (160 caractères max) et un type reconnu.`);
    }
    if (codes.has(code.toLocaleLowerCase())) throw new TypeError(`Le code ${code} est répété dans le JSON.`);
    codes.add(code.toLocaleLowerCase());
    const hasLat = site.latitude !== undefined && site.latitude !== null && site.latitude !== "";
    const hasLon = site.longitude !== undefined && site.longitude !== null && site.longitude !== "";
    if (hasLat !== hasLon) throw new TypeError(`Le site ${name} doit avoir les deux coordonnées ou aucune.`);
    let latitude = null, longitude = null;
    if (hasLat) {
      if (typeof site.latitude !== "number" || typeof site.longitude !== "number") {
        throw new TypeError(`Les coordonnées du site ${name} doivent être des nombres JSON.`);
      }
      latitude = site.latitude; longitude = site.longitude;
      if (!Number.isFinite(latitude) || latitude < -90 || latitude > 90 ||
          !Number.isFinite(longitude) || longitude < -180 || longitude > 180) {
        throw new TypeError(`Les coordonnées du site ${name} sont hors limites.`);
      }
    }
    const metadata = {};
    for (const field of ["crop", "soil_type", "irrigation", "planting_date", "notes"]) {
      const clean = cleanOptionalText(site[field], field);
      if (clean !== undefined) metadata[field] = clean;
    }
    if (site.area_ha !== undefined && site.area_ha !== null && site.area_ha !== "") {
      if (typeof site.area_ha !== "number") throw new TypeError(`La surface du site ${name} doit être un nombre JSON.`);
      const area = site.area_ha;
      if (!Number.isFinite(area) || area <= 0 || area > 1_000_000) {
        throw new TypeError(`La surface du site ${name} doit être un nombre positif en hectares.`);
      }
      metadata.area_ha = area;
    }
    if (metadata.planting_date) {
      const date = new Date(`${metadata.planting_date}T00:00:00.000Z`);
      if (!/^\d{4}-\d{2}-\d{2}$/.test(metadata.planting_date) ||
          !Number.isFinite(date.getTime()) || date.toISOString().slice(0, 10) !== metadata.planting_date) {
        throw new TypeError(`La date de plantation du site ${name} doit être une date valide au format AAAA-MM-JJ.`);
      }
    }
    return { code, name, locationType, latitude, longitude, metadata };
  });
  return Object.freeze({ schema: SCHEMA, version: 1, sites: Object.freeze(sites) });
}
