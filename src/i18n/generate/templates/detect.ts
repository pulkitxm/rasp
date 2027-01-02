import {
  defaultLocale,
  detectLocale,
  type Domain,
  type Locale,
  locales,
} from "./settings";

type Spoken = {
  base: string;
  language: string;
  script: string;
  region: string;
  given: number;
};

const near = `
1 nb:no no:nb
4 de:gsw,lb bs:hr,sh hr:bs,sh sr:sh sh:bs,hr,sr aa:ssy ssy:aa
8 no:da da:no,nb nb:da
10 rw:rn rn:rw az:azb et:vro lv:ltg kok:knn kpe:gkp sc:sdc,sdn,sro sq:aae,aat,aln syr:aii uz:uzs yi:yih mn:mvf ne:dty om:gax,hae,orc or:spv ps:pbt,pst iu:ikt gn:gnw,gui,gun,nhd ff:ffm,fub,fue,fuf,fuh,fui,fuq,fuv
10 ar:aao,abh,abv,acm,acq,acw,acx,acy,adf,aeb,aec,afb,apc,apd,arq,ars,ary,arz,auz,avl,ayh,ayl,ayn,ayp,bbz,pga,shu,ssh
10 ms:bjn,btj,bve,bvu,coa,dup,hji,id,jak,jax,kvb,kvr,kxd,lce,lcf,liw,max,meo,mfa,mfb,min,mqg,msi,mui,orn,ors,pel,pse,tmw,urk,vkk,vkt,xmm,zlm,zmi
10 mg:bhr,bjq,bmm,bzc,msh,skg,tdx,tkg,txy,xmv,xmw kln:enb,eyo,niq,oki,pko,sgc,tec,tuy luy:ida,lkb,lko,lks,lri,lrm,lsm,lto,lts,lwg,nle,nyd,rag
10 qu:qub,qud,quf,qug,quh,quk,qul,qup,qur,qus,quw,qux,quy,qva,qvc,qve,qvh,qvi,qvj,qvl,qvm,qvn,qvo,qvp,qvs,qvw,qvz,qwa,qwc,qwh,qws,qxa,qxc,qxh,qxl,qxn,qxo,qxp,qxr,qxt,qxu,qxw
10 zh:cdo,cjy,cnp,cpx,csp,czh,czo,gan,hak,hnm,hsn,luh,lzh,mnp,nan,sjc,wuu,yue
20 en:af,chr,cy,ga,gd,haw,is,mi,pcm es:ay,ca,eu,gl,gn ur:bal ru:be zh:bo,ug,za fr:br,co,crs,ht,oc sk:cs cs:sk da:fo nl:fy id:jv,su it:la,scn hi:mai nb:nn nn:nb,no no:nn de:rm
30 ru:ab,az,hy,kk,ky,mn,tg,tk,tt,uz hi:bh,gu,mr,sa fil:ceb ar:ckb tr:ku id:ms fr:kg,ln,lua,mg,rn,wo es:qu
30 en:ach,ak,am,bem,bn,ee,eo,gaa,ha,ia,ig,ka,km,kn,kri,lg,lo,loz,mfe,ml,mt,my,ne,nso,ny,nyn,om,or,pa,ps,rw,sd,si,sn,so,sq,st,sw,ta,te,ti,tlh,tn,to,tum,ur,xh,yi,yo,zu
35 en:rn fr:rw
`;
const farther = new Map<string, number>();
for (const line of near.trim().split("\n")) {
  const [distance, ...groups] = line.split(" ");
  for (const group of groups) {
    const [offered = "", wanted = ""] = group.split(":");
    for (const each of wanted.split(","))
      farther.set(`${each} ${offered}`, Number(distance));
  }
}
const otherScript =
  "am en,az ru,bn en,bo zh,hy ru,ka en,km en,kn en,lo en,ml en,my en,ne en,or en,pa en,ps en,sd en,si en,ta en,te en,ti en,tk ru,ur en,uz ru,yi en,za zh".split(
    ",",
  );
const inLatin = ["ar", "bn", "gu", "hi", "kn", "ml", "mr", "ta", "te"];
const america =
  "AG AI AR AW BB BL BM BO BQ BR BS BV BZ CA CL CO CR CU CW DM DO EC FK GD GF GL GP GS GT GY HN HT JM KN KY LC MF MQ MS MX NI PA PE PM PR PY SR SV SX TC TT US UY VC VE VG VI 003 005 013 019 021 029 419";
const together: { readonly [language: string]: string } = {
  ar: "DZ EH LY MA MR TN",
  en: "AS CA GU MH MP PH PR UM US VI",
  es: america,
  pt: america,
  "zh-Hant": "HK MO",
};

function spoken(tag: string): Spoken {
  const { language, script, region } = new Intl.Locale(tag);
  const full = new Intl.Locale(tag).maximize();
  const likely = new Intl.Locale(
    ["und", full.script, full.region].filter(Boolean).join("-"),
  ).maximize();
  return {
    base: [language, script, region].filter(Boolean).join("-"),
    language: full.language,
    script: full.script ?? likely.script ?? "Latn",
    region: full.region ?? likely.region ?? "US",
    given: (script ? 2 : 0) + (region ? 1 : 0),
  };
}

function scriptDistance(wanted: Spoken, offered: Spoken): number {
  if (wanted.script === offered.script) return 0;
  if (wanted.language !== offered.language) {
    const isListed = otherScript.includes(
      `${wanted.language} ${offered.language}`,
    );
    return isListed &&
      [wanted, offered].every(
        (each) => spoken(each.language).script === each.script,
      )
      ? 10
      : 50;
  }
  if (wanted.language === "sr") return 5;
  return wanted.script === "Latn" &&
    (inLatin.includes(wanted.language) || offered.script === "Hans")
    ? 20
    : 50;
}

function regionDistance(wanted: Spoken, offered: Spoken): number {
  if (wanted.region === offered.region) return 0;
  const { language, script } = offered;
  const group =
    wanted.language === language && wanted.script === script
      ? (together[language] ?? together[`${language}-${script}`])
      : undefined;
  if (group === undefined) return 4;
  const [one, other] = [wanted.region, offered.region].map((each) =>
    group.includes(each),
  );
  if (one !== other || wanted.region === "001" || offered.region === "001")
    return 5;
  return language === "en" &&
    !one &&
    [wanted.region, offered.region].includes("GB")
    ? 3
    : 4;
}

function distance(wanted: Spoken, offered: Spoken): number {
  const language =
    wanted.language === offered.language
      ? 0
      : (farther.get(`${wanted.language} ${offered.language}`) ?? 80);
  return (
    language +
      scriptDistance(wanted, offered) +
      regionDistance(wanted, offered) || (wanted.given ^ offered.given) / 8
  );
}

function isLikelier(one: Spoken, other: Spoken): boolean {
  if (one.language !== other.language) return false;
  const usual = spoken(one.language);
  return one.script === other.script
    ? one.region !== other.region && one.region === usual.region
    : one.script === usual.script;
}

function wantedTags(header: string): string[] {
  const entries = header.split(",").map((entry) => {
    const [tag = "", ...options] = entry.split(";").map((part) => part.trim());
    const quality = options
      .map((each) => /^q\s*=\s*(.+)$/i.exec(each)?.[1])
      .find(Boolean);
    return {
      tag,
      quality: quality === undefined ? 1 : Number.parseFloat(quality),
    };
  });
  const asked = entries
    .filter(({ tag, quality }) => tag && quality > 0)
    .sort((a, b) => b.quality - a.quality);
  return Intl.getCanonicalLocales(asked.map(({ tag }) => tag));
}

const usual = ["en", "en-GB", "es", "es-419", "pt-BR", "pt-PT"].map(spoken);

function isSame(one: Spoken, other: Spoken): boolean {
  return (
    one.language === other.language &&
    one.script === other.script &&
    one.region === other.region
  );
}

type Offered = Spoken & { locale: Locale };
const prepared = new Map<string, Offered[]>();

function offeredIn(among: readonly Locale[], home: Locale): Offered[] {
  const id = [home, ...among].join();
  const known = prepared.get(id);
  if (known) return known;
  const own = spoken(home);
  const rank = (each: Spoken) =>
    isSame(each, own) ? 0 : usual.some((one) => isSame(each, one)) ? 1 : 2;
  const offered = among
    .map((locale) => ({ ...spoken(locale), locale }))
    .sort((a, b) => rank(a) - rank(b) || b.locale.length - a.locale.length);
  prepared.set(id, offered);
  return offered;
}

export function acceptedLocale(
  header: string | null | undefined,
  among: readonly Locale[] = locales,
  home: Locale = defaultLocale,
): Locale | undefined {
  const known = among.find((each) => each === home);
  try {
    const offered = offeredIn(among, home);
    let found: Locale | undefined;
    let limit = 50;
    for (const tag of wantedTags(header || "*")) {
      const wanted = spoken(tag);
      const exact = offered.find(({ base }) => base === wanted.base);
      if (exact) return exact.locale;
      let best: { far: number; each: Offered } | undefined;
      for (const each of offered) {
        const far = distance(wanted, each);
        if (
          !best ||
          far < best.far ||
          (far === best.far && far >= 1 && isLikelier(each, best.each))
        )
          best = { far, each };
      }
      if (best && best.far < limit) {
        found = best.each.locale;
        limit = best.far;
      }
      limit -= 5;
      if (limit <= 0) break;
    }
    return found ?? known;
  } catch {
    return undefined;
  }
}

export function preferredLocale(
  stored: string | undefined,
  accepted: string | null | undefined,
  domain?: Domain,
): Locale | undefined {
  if (!detectLocale) return undefined;
  const among = domain
    ? locales.filter(
        (each) =>
          each === domain.defaultLocale || domain.locales.includes(each),
      )
    : locales;
  const known = among.find((each) => each === stored);
  return (
    known ??
    (detectLocale === "cookie"
      ? undefined
      : acceptedLocale(accepted, domain?.locales, domain?.defaultLocale))
  );
}
