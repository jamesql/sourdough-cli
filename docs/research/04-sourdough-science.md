# 04 — Sourdough science and craft, mapped to game mechanics

Real baking knowledge detailed enough to drive a simulation, then a proposed set of hidden variables and the care-to-loaf mapping. Sourdough is full of folklore. I flag disagreements and anecdotal sources explicitly.

---

## 1. Starter biology

### 1.1 Who lives in the jar
- **Two partners.** Wild yeasts produce CO₂ (rise) and ethanol. **Lactic acid bacteria (LAB)** produce lactic and acetic acid (sourness) and some CO₂.
- **Ratio.** LAB outnumber yeast by roughly 100:1 in a mature starter. A lecture deck gives 10:1 to 100:1 ([search summary citing Traynor & Ahmad deck](https://indico.in2p3.fr/event/24316/attachments/65277/90910/Sourdough(Traynor&Ahmad).pdf); 100:1 also commonly cited (unverified primary)). A healthy starter has about **10⁹ active bacterial cells per gram** (Michael Gänzle, quoted in [Scienceline](https://scienceline.org/2021/01/death-of-a-sourdough/)).
- **Global survey (Landis et al., eLife 2021, 500 starters)** ([PMC7837699](https://pmc.ncbi.nlm.nih.gov/articles/PMC7837699)):
  - *Saccharomyces cerevisiae* was more than 50% of fungal reads in **77%** of starters.
  - LAB + acetic acid bacteria (AAB) were more than 97% of bacterial reads.
  - *L. sanfranciscensis* (now *Fructilactobacillus*) dominated where present, was negatively associated with *L. plantarum* and *L. brevis*, and was enriched in **older** and commercially sourced starters. **Younger starters were dominated by *L. plantarum* and *L. brevis*.**
  - **AAB above 1% in about 29% of starters. AAB abundance correlated negatively with dough rise rate (ρ = −0.51)** and strongly with vinegar aroma.
  - Geography did not predict composition. Maintenance and origin mattered more. Storage, feeding frequency and refrigeration together explained under 10% of community variation.
- **Temperature optima** (Gänzle et al. modelling): *L. sanfranciscensis* grows best around **32–33 °C**, and the yeast *Candida milleri* (now *Kazachstania humilis*) at about **27 °C**, lower than the lactobacilli ([PMC106434](https://pmc.ncbi.nlm.nih.gov/articles/PMC106434); search summary). Other sources give overlapping ranges of 30–40 °C for LAB and 30–35 °C for wild yeast ([deck](https://indico.in2p3.fr/event/24316/attachments/65277/90910/Sourdough(Traynor&Ahmad).pdf)). **Sources disagree on exact optima.** The robust takeaway is that **warmer favours bacteria (more acid), cooler favours yeast relative to bacteria**.

### 1.2 The rise-and-fall cycle after a feed
1. **Lag** (0–2 h): microbes diluted, little visible activity.
2. **Growth/rise**: bubbles form, volume grows. At 24 °C, Maurizio Leo's 1:5:5-ish routine (20 g starter : 100 g flour : 100 g water, i.e. 20% inoculation) ripens in **about 12 hours**. His example starter reached a bit over 100% rise about 4 hours after refreshing ([The Perfect Loaf](https://www.theperfectloaf.com/how-do-i-feed-my-sourdough-starter/)).
3. **Peak / dome**: the surface is convex and often cracked. "At its best right before it deflates" ([America's Test Kitchen](https://www.americastestkitchen.com/lessons/articles/2345-troubleshooting-your-gluten-free-sourdough-starter?classId=1623)). One guide says use it within 30–60 min of a full dome ([Frugal Organic Mama](https://frugal-organic-mama.pages.dev/blog/how-to-know-when-sourdough-starter-is-ready/)).
4. **Collapse**: the dome falls, leaving streaks on the glass above the surface (the high-water mark), and the starter turns more sour.
5. **Starvation**: acid accumulates, then hooch forms (§3).

### 1.3 What changes the cycle

| Factor | Effect | Source |
|---|---|---|
| Temperature | Warmer = faster. KA: warmer kitchen means it rises and needs feeding sooner. Leo recommends 24–26 °C for activity | [KA feeding](https://www.kingarthurbaking.com/recipes/feeding-and-maintaining-your-sourdough-starter-recipe); [TPL](https://www.theperfectloaf.com/how-do-i-feed-my-sourdough-starter/) |
| Feeding ratio (starter:flour:water) | Larger carryover = faster ripening; smaller (1:5:5, 1:10:10) = slower peak, milder. Leo raises carryover to about 25% in winter | [TPL](https://www.theperfectloaf.com/how-do-i-feed-my-sourdough-starter/) |
| KA routine | 1:1:1 by weight, daily feeding at room temperature | [KA](https://www.kingarthurbaking.com/recipes/feeding-and-maintaining-your-sourdough-starter-recipe) |
| Hydration | Stiff (50–65%) vs liquid (100%+). Common claim: stiffer/cooler leans acetic, wetter/warmer leans lactic. **Disputed**: forum experts argue time and whole grains matter more, and a Debra Wink attribution says *higher* temperature increases sourness | [TPL on sourness](https://www.theperfectloaf.com/how-to-make-sourdough-bread-more-or-less-sour/); [Fresh Loaf](https://www.thefreshloaf.com/comment/429492) |
| Flour | Whole grain/rye = more food, enzymes and microbes, so faster and more acetic. Leo uses 30% whole rye; KA suggests adding rye or whole wheat to revive | [TPL](https://www.theperfectloaf.com/how-do-i-feed-my-sourdough-starter/); [KA forgot to feed](https://www.kingarthurbaking.com/blog/2023/10/18/forgot-to-feed-starter) |
| Fridge (~4 °C) | Activity slows drastically; feed about weekly | [KA](https://www.kingarthurbaking.com/blog/2023/10/18/forgot-to-feed-starter) |

---

## 2. Creating a starter from scratch: days 1–14

### 2.1 Typical schedule (King Arthur)
- **Day 1**: 113 g whole wheat or pumpernickel + 113 g water at 20–21 °C (68–70 °F). Often no activity in the first 24 h.
- **Day 2**: discard down, feed with all-purpose flour and water.
- **Days 3–5**: feed every 12 h. By day 3 "some activity — bubbling; a fresh, fruity aroma". **By end of day 5 it should at least double in 6–8 h.**
- **Days 6–7**: keep feeding twice daily if still sluggish ([KA guide](https://www.kingarthurbaking.com/guides/sourdough/create)).
- Food Network says it can bake by day 5–6 at 24–27 °C ([Food Network](https://www.foodnetwork.com/recipes/packages/baking-guide/yeasted-breads/how-to-make-sourdough-starter)). KA elsewhere says a new starter "might stop rising for a week or more" ([KA not rising](https://www.kingarthurbaking.com/blog/2024/12/19/why-is-my-sourdough-starter-not-rising)). **Sources disagree on how fast**, and real variance is large.

### 2.2 The false rise and the quiet period (central to a 7-day arc)
- **Days 1–3: false rise.** A dramatic early bubble-up is a **bacterial bloom**, often attributed to *Leuconostoc* and other gas-producing bacteria rather than yeast ([The Sourdough Journey stall-point PDF](https://thesourdoughjourney.com/wp-content/uploads/2023/11/TSJ-The-Stall-Point-Test-for-New-Sourdough-Starters.pdf); [Skool post](https://assets.skool.com/f/f77c09755ef945589bfbd78b562e94eb/0ee1226a9f9e4106ad1debc13a45e77c87de9c83d35441b59a0f19087187e103)). King Arthur's 2026 article frames it as a "feeding frenzy" of wild yeasts and bacteria followed by die-off as acidity rises and microbes release compounds that kill competitors. It names no species ([KA "fake out"](https://www.kingarthurbaking.com/blog/2026/08/17/beware-the-sourdough-starter-fake-out)).
- **Days ~4–6: quiet period.** Forum experiments (Debra Wink's pineapple-juice work, as reported) found gas-producing bacteria stop at about **pH 4.5**, while yeast growth doesn't start until about **pH 3.5**, hence a lull ([Fresh Loaf](https://www.thefreshloaf.com/comment/178223)). These pH numbers come from forum-reported experiments, not peer-reviewed work. The Sourdough Journey says to expect "three days of slow growth (typically days 4, 5 and 6)" ([TSJ](https://thesourdoughjourney.com/wp-content/uploads/2023/11/TSJ-The-Stall-Point-Test-for-New-Sourdough-Starters.pdf)).
- **Days ~5–10+: real activity.** The yeast population establishes, and rise becomes predictable. The starter is ready when it **doubles (or triples) within 6–8 h of feeding, repeatably** ([KA fake out](https://www.kingarthurbaking.com/blog/2026/08/17/beware-the-sourdough-starter-fake-out); [KA forgot to feed](https://www.kingarthurbaking.com/blog/2023/10/18/forgot-to-feed-starter)).
- **Maturity keeps developing for weeks**: the microbial community shifts from *L. plantarum/brevis* to *L. sanfranciscensis* in older starters ([eLife](https://pmc.ncbi.nlm.nih.gov/articles/PMC7837699)). A young starter is also more vulnerable during the first 6–10 days ([KA troubleshooting](https://www.kingarthurbaking.com/blog/2018/03/09/sourdough-starter-troubleshooting)).

**Game arc implication**: Day 1–2 excitement (bubbles!), day 3–5 the "is it dead?" scare, which is a great teaching and emotional beat, then day 5–7 the real rise. A day-7 bake is **realistic but early**: real bakers would call a week-old starter usable but young, and bread made from it typically milder and less vigorous (unverified as a quantified claim). See §9 for the premise check.

---

## 3. Neglect, warning signs and revival

### 3.1 Hooch and smells
- **Hooch** is a thin liquid layer of alcohol and water from hungry yeast, harmless; stir it in or pour it off ([KA](https://www.kingarthurbaking.com/blog/2023/10/18/forgot-to-feed-starter); [Tasting Table](https://tastingtable.com/1601330/red-flags-sourdough-starter-bad)). It can turn the starter grey temporarily ([KA did I kill it](https://www.kingarthurbaking.com/blog/2021/09/02/did-i-kill-my-sourdough-starter)).
- **Colour progression** of neglect (KA article, context is a forgotten starter, apparently refrigerated (unverified context)):
  - about 1 week: thin clear to light amber hooch
  - 1 month: darker hooch, slowed starter
  - 2 months: slightly darker still
  - 6+ months: hooch almost black, or dried into a **dark grey wrinkled skin**; peel it off and the starter beneath is usually usable
  - 1 year+: may dry into a **chalky block**; revival possible but not guaranteed ([KA did I kill it](https://www.kingarthurbaking.com/blog/2021/09/02/did-i-kill-my-sourdough-starter))
- **Acetone / nail-polish-remover smell**: a hunger signal. KA says alcohol, vinegar or nail-polish-remover smells alone are not a problem (same source). The underlying chemistry (ethyl acetate from stressed yeast) is commonly cited but unverified here.
- **Sourness shift**: longer starvation = more acid. Acetic is the sharp, vinegary acid you can *smell* (higher vapour pressure); lactic is milder and yoghurty ([search summary of sourness sources](https://www.theperfectloaf.com/how-to-make-sourdough-bread-more-or-less-sour/)).

### 3.2 Genuinely bad signs vs harmless
| Sign | Verdict | Source |
|---|---|---|
| Hooch (clear → amber → grey → black) | Harmless | [KA](https://www.kingarthurbaking.com/blog/2021/09/02/did-i-kill-my-sourdough-starter) |
| Grey colour after hooch | Harmless | same |
| Acetone/alcohol/vinegar smell | Harmless (hungry) | same |
| **Pink or orange tint or streak** | **Discard** ("a sure sign") | [KA troubleshooting](https://www.kingarthurbaking.com/blog/2018/03/09/sourdough-starter-troubleshooting) |
| Bright pink in white-flour starter | Possibly *Serratia marcescens* | [Milk and Pop](https://milkandpop.com/sourdough-starter-troubleshooting/) |
| Slight pink with rye | Possibly flour colour, not spoilage | [search summary](https://www.farmhouseonboone.com/moldy-sourdough-starter) |
| Fuzzy mould (green/black/white/blue) | **Discard** | [Tasting Table](https://tastingtable.com/1601330/red-flags-sourdough-starter-bad); [Colorado State Ext.](https://extension.colostate.edu/resource/sourdough-starter-best-practices/) |
| Rotten-cheese/foul smell | Bad; "if you wouldn't want to eat it" | [KA](https://www.kingarthurbaking.com/blog/2021/09/02/did-i-kill-my-sourdough-starter); [Scienceline](https://scienceline.org/2021/01/death-of-a-sourdough/) |

### 3.3 Room temperature vs fridge: neglect timelines (owner's question)
- **Room temperature**: needs feeding about once a day ([Scienceline](https://scienceline.org/2021/01/death-of-a-sourdough/)). A starter left unfed for **about two weeks at room temperature developed mould and a rotten-cheese smell** (single anecdote, same source). KA shows a two-week room-temperature neglect example in troubleshooting ([KA](https://kingarthurbaking.com/blog/2018/03/09/sourdough-starter-troubleshooting-2)). One Food52 user's starter was fine after a week out ([Food52](https://food52.com/hotline/46026-sourdough-starter-is-grey-after-leaving-it-out-but-smells-fine-is-it-okay)).
  - **Mechanism**: LAB acid normally keeps pH too low for mould. Under starvation, acid builds until "the lactics … kill themselves eventually" (Gänzle), and opportunists from flour, hands and environment break down proteins and fats, producing foul smells ([Scienceline](https://scienceline.org/2021/01/death-of-a-sourdough/)). **There is no controlled lab study of starter death** (Erin McKenney, same source).
- **Fridge**: "months (months!)" without food, likened to a cactus ([KA](https://www.kingarthurbaking.com/blog/2023/10/18/forgot-to-feed-starter)). Anecdotes report survival after 4 to 8+ months ([KA comments via search summary](https://www.kingarthurbaking.com/blog/2021/09/02/did-i-kill-my-sourdough-starter)).
- **Dried**: viable for over a decade in KA reports. Vendors recommend activating within 12–18 months ([You Knead Sourdough](https://www.youkneadsourdough.com.au/blogs/faq/how-long-do-dried-starter-and-flour-last); [KA on hold](https://www.kingarthurbaking.com/blog/2015/05/01/putting-your-sourdough-starter-on-hold)).
- **Summary for game pacing** (my synthesis; numbers are anecdotal):

| Storage | Hungry (hooch) | Sluggish, needs several feeds | Real risk of spoilage | "Dead" |
|---|---|---|---|---|
| Counter, ~21–24 °C | ~12–24 h after peak (unverified exact) | 2–5 days | ~1–2 weeks (mould) | ~2+ weeks |
| Fridge, ~4 °C | ~1 week | 1–2 months | many months | rarely; ≥ 1 year "chalky" |
| Dried flakes | — | — | — | decade+ |

### 3.4 Revival
- KA procedure: stir in the hooch, keep 50 g and discard the rest, feed 50 g flour + 50 g warm water, rest at 24–26 °C, check at 12 h for bubbles, keep feeding until it doubles within 12 h (may take several days), then until it doubles in 6–8 h for baking. **If there is no activity after 3–4 days of daily feeds, start over** ([KA did I kill it](https://www.kingarthurbaking.com/blog/2021/09/02/did-i-kill-my-sourdough-starter)).
- Revival typically takes 3–5 days, sometimes a week ([search summary: MasterClass/Crave the Good](https://www.masterclass.com/articles/how-to-revive-sourdough-starter)).

---

## 4. Readiness tests
- **Doubling in 6–8 h, predictably**: the most-cited standard ([KA](https://www.kingarthurbaking.com/blog/2023/10/18/forgot-to-feed-starter)). Use a rubber band or a mark on the jar ([Farmhouse on Boone](https://farmhouseonboone.com/?p=45402)).
- **Dome then collapse**: use at the dome or just after ([ATK](https://www.americastestkitchen.com/lessons/articles/2345-troubleshooting-your-gluten-free-sourdough-starter?classId=1623)).
- **Float test**: drop a spoonful in water. KA tested it and found it "simply too unreliable" ([KA myths](https://cmsprod.kingarthurbaking.com/blog/2024/04/24/sourdough-myths)). It gives false positives (still-rising starter floats) and false negatives (liquid >100% hydration sinks; past-peak sinks) ([Pantry Mama](https://pantrymama.com/sourdough-float-test/)). *Great game material*: a `starter float` mini-test that is sometimes wrong, with a tooltip explaining why.
- **Smell/texture descriptors**: young: funky, cheesy, "gym sock" (new starters often smell funky (Tim Chin, [Scienceline](https://scienceline.org/2021/01/death-of-a-sourdough/))); healthy: fresh, fruity, yoghurty, beery ([KA guide](https://www.kingarthurbaking.com/guides/sourdough/create)); hungry: acetone, vinegar; at peak: airy, webby, mousse-like, stringy gluten strands when pulled (descriptors common in baking writing; unverified single source).

---

## 5. Storage, lifecycle and culture
- **Fridge maintenance**: feed weekly, leave out a few hours after feeding before chilling, and give 1–2 room-temperature feeds before baking ([KA](https://www.kingarthurbaking.com/blog/2023/10/18/forgot-to-feed-starter)).
- **Discard**: the portion removed before feeding. It is used in pancakes, crackers, waffles and pizza (common knowledge, unverified source). A "discard recipe" side-loop is a game feature.
- **Drying**: spread thin, dry, crumble into flakes, store airtight. Reactivation takes a couple of days to a week ([Homestead & Chill](https://homesteadandchill.com/how-to-dehydrate-dry-sourdough-starter/); [ATK](https://www.americastestkitchen.com/articles/8043-how-to-dry-and-store-sourdough-starter)). There is also a story of a 2-year-old dried starter becoming fully active in 5 days ([search summary](https://world.hey.com/anne.dovel/how-to-reactivate-dried-sourdough-starter-44c26b54)).
- **Sharing**: friends give starter in jars or as dried flakes. This maps directly to "gift via export code".
- **Naming**: bakers treat starters like pets. Pun names like "Clint Yeastwood", "Barack Doughbama" and "Marilyn MonDough" are common ([AOL/Allrecipes](https://www.aol.com/call-sourdough-starter-bread-bakers-202601260.html); [That Sourdough Gal](https://thatsourdoughgal.com/best-sourdough-starter-names-ideas-inspiration/)). "Bread Pitt" was not found in sources (unverified).
- **Famous old starters**: Boudin Bakery (San Francisco) claims continuity since **1849** ([Gastro Obscura](https://assets.atlasobscura.com/foods/sourdough-starter-san-francisco)). **Puratos Sourdough Library**, St. Vith, Belgium: Puratos says **148 sourdoughs from 31 countries (2023)**. Earlier counts were 105–125, and the library was founded around 2013 ([Puratos heritage](https://puratos.com/sustainability/heritage); [Wikipedia](https://en.wikipedia.org/wiki/The_Puratos_Sourdough_Library)). Ages are anecdotal; you can't carbon-date a culture ([A-Z Animals](https://a-z-animals.com/blog/the-oldest-sourdough-starter-still-in-use-today/)).

---

## 6. The bake

### 6.1 Process and vocabulary
| Step | What | Typical numbers |
|---|---|---|
| **Levain build** | Feed starter specifically for the dough | Use when just ripe. Over-fermented starter adds proteases that weaken gluten ([TPL open crumb](https://www.theperfectloaf.com/how-to-bake-open-crumb-sourdough-bread/)) |
| **Autolyse** | Flour + water rest before salt/levain | 30–60 min (same source) |
| **Mix** | Develop gluten (windowpane test) | Under-developed = dense; over-mixed = too elastic (same source) |
| **Bulk fermentation** | Main rise, with stretch & folds in the first hours | Target rise depends on dough temperature: at 27 °C about 30% rise (Tartine), at 21 °C about 75–100% ([The Sourdough Journey](https://thesourdoughjourney.com/the-mystery-of-percentage-rise-in-bulk-fermentation/)). Rough times: 27 °C about 5.5 h to 30%; 24 °C 5–7 h to 50%; 21 °C 8–12 h to 75% (social-media chart, approximate) |
| **Shape** | Pre-shape, bench rest, final shape (boule/batard) | Rough shaping ruptures bubbles and tightens crumb; batards open more easily ([TPL](https://www.theperfectloaf.com/how-to-bake-open-crumb-sourdough-bread/)) |
| **Final proof / cold retard** | Proof to about 75–80% of full height, or retard in fridge overnight | Poke test: slow spring-back = ready; immediate = underproofed; stays dented = overproofed (same source) |
| **Score** | Razor (lame) cut at a shallow angle | Controls expansion and creates the **ear** |
| **Bake** | Steam (Dutch oven lid on), then lid off to brown | Steam delays crust set, so more oven spring ([Fresh Loaf](https://www.thefreshloaf.com/comment/426859)). Temperature and timing commonly 230–260 °C, lid on 20 min then off 20–25 min (unverified single source) |
| **Cool** | Rest before slicing | Slicing hot causes a gummy crumb ([search summary](https://www.thefreshloaf.com/node/64422/good-underproofed-and-overproofed-crumb-examples)) |

**Baker's percentages**: flour = 100%; everything else is a percentage of flour weight. Typical: water 70–80% for mostly white flour; Leo goes up to 85% with high-protein flour ([TPL](https://www.theperfectloaf.com/how-to-bake-open-crumb-sourdough-bread/)); salt about 2%; levain 10–20% (unverified typical range). Flour protein 11–13% is the "sweet spot" for open crumb; above 13% can be "chewy and gummy" (same source).

### 6.2 Loaf attributes and their causes

| Attribute | Good outcome | Failure modes and causes | Sources |
|---|---|---|---|
| **Oven spring / volume** | Tall, domed | **Flat/spread**: overproofed (gluten breakdown) or weak gluten development. **Excessive spring with U-shaped bottom + top ruptures**: underproofed | [TPL](https://www.theperfectloaf.com/how-to-bake-open-crumb-sourdough-bread/); [Fresh Loaf](https://www.thefreshloaf.com/node/52562/poor-oven-spring-and-ear-grigne) |
| **Ear** (grigne) | Pronounced flap along the score | Needs good gluten development, correct proof, steam, decent scoring. Spreading after scoring suggests under-development or over-fermentation. Very cold dough from the fridge may give poor ears (disputed) | [Fresh Loaf](https://www.thefreshloaf.com/node/68073/bakers-lend-me-your-ears) |
| **Crust colour** | Deep golden to mahogany | **Pale**: overproofed (sugars consumed) or too short a bake | [Fresh Loaf / search summary](https://forum.breadtopia.com/t/underproofed-vs-overproofed/23781) |
| **Blistering** | Small surface blisters | Comes from **cold retard**: CO₂ dissolved in cold dough escapes under the cooked skin; needs steam | [Fresh Loaf](https://www.thefreshloaf.com/comment/426859); [Pantry Mama](https://pantrymama.com/how-to-get-blisters-on-sourdough-bread/) |
| **Crumb: open, even ("honeycomb/lacy")** | Glossy, irregular-but-even holes | Ripe levain, good development, enough fermentation, gentle shaping, adequate hydration | [TPL](https://www.theperfectloaf.com/how-to-bake-open-crumb-sourdough-bread/) |
| **Crumb: tight** | Sandwich-like | Rough shaping, under-development, over-fermented starter, overproofing (tighter, denser), whole wheat | same |
| **Crumb: gummy** | — | Underproofed dense patches, high-protein flour, underbaked, sliced hot | same; [Fresh Loaf](https://www.thefreshloaf.com/node/64422/good-underproofed-and-overproofed-crumb-examples) |
| **Crumb: tunnels / big holes up top** | — | Underproofed (tunnels in the upper half) | [Breadtopia forum](https://forum.breadtopia.com/t/underproofed-vs-overproofed/23781) |
| **"Fool's crumb"** | — | Mix of very tight crumb and big irregular holes. Looks open but is usually **underfermented**; some readers argue over-fermented for specific photos | [Breadtopia glossary](https://breadtopia.com/?p=35988); [Fresh Loaf](https://www.thefreshloaf.com/comment/463615); [Pantry Mama](https://www.pantrymama.com/underfermentedsourdough) |
| **Collapsed / dense bottom layer** | — | Overproofed: big bubbles collapse, structure rips | [Fresh Loaf](https://www.thefreshloaf.com/node/64422/good-underproofed-and-overproofed-crumb-examples) |
| **Sourness** | Balanced | Longer and cooler fermentation, stiffer levain, whole grain = more sour (disputed details, §1.3). AAB-rich starters taste vinegary ([eLife](https://pmc.ncbi.nlm.nih.gov/articles/PMC7837699)) | |
| **Flavour depth** | Complex | Mature starter, long cold retard (general baking consensus, unverified) | |

Leo says he prefers slightly overproofed to underproofed bread for flavour ([TPL](https://www.theperfectloaf.com/how-to-bake-open-crumb-sourdough-bread/)).

---

## 7. Community culture, vocabulary and memes
- **Pandemic sourdough (2020)**: yeast shortages pushed people to sourdough. Google interest peaked between 19 April and 2 May 2020. Sourdough was the top-searched bread recipe of 2020 and #3 overall in recipes ([Sustain/Google](https://www.sustainweb.org/news/dec20-the-year-the-world-sought-sourdough-bread-google/); [WEF](https://weforum.org/agenda/2020/12/google-most-popular-search-2020)). Claims of a "500%" vs "83%" search increase conflict ([search summary](https://justthenews.com/nation/culture/sourdough-breads-popularity-remains-elevated-after-surge-interest-during-covid)).
- **Crumb shots**: the cut-loaf cross-section photo is the community's status symbol (r/Sourdough culture; unverified source). This is the **direct inspiration for the slice-reveal animation and share card**.
- Vocabulary for flavour text: levain, mother, hooch, discard, autolyse, bulk, stretch & fold, coil fold, lamination, banneton, lame, ear, grigne, oven spring, crumb, open crumb, fool's crumb, windowpane, poke test, aliquot jar, Dutch oven, cold retard, baker's percentage.
- Memes/jokes (unverified as sourced items, common internet culture): "bread dad", naming the starter like a pet, "my starter is older than my relationship", babysitting someone's starter while they're on holiday, the pandemic sourdough-to-banana-bread pipeline.

---

## 8. Proposed simulation model (hidden variables)

A design proposal grounded in §1–6. All numbers are tunable starting points (my synthesis, not sourced constants).

### 8.1 State variables
| Variable | Range | Meaning | Grounding |
|---|---|---|---|
| `Y` yeast | 0–1 (log-scaled population) | Leavening power | §1.1 |
| `B` LAB | 0–1 | Acid production, mould defence | §1.1 |
| `G` "gassy bloom" bacteria | 0–1 | Early false-rise bacteria; die out as pH drops below ~4.5 | §2.2 |
| `AAB` acetic bacteria | 0–1 | Vinegar note; reduces rise (ρ = −0.51) | eLife |
| `food` | 0–1 | Available sugars/starch, reset by feeding | §1.2 |
| `pH` | ~3.4–6.0 | Falls with `B` activity; gates `G` and mould | §2.2 |
| `lactic`, `acetic` | ≥ 0 | Acid profile → flavour | §1.3 |
| `hydration` | 50–125% | Set by feeding choices | §1.3 |
| `flour_mix` | % white/whole/rye | Food richness, speed, acetic lean | §1.3 |
| `temp_c` | e.g. 18–28 counter, 4 fridge | From a "where is it" state plus seasonal/time-of-day drift | §1.3 |
| `storage` | counter / fridge / dried | Multiplies all rates | §3.3 |
| `rise` | 0–3× | Current height vs post-feed height (visual) | §1.2 |
| `peak_ts` | timestamp | Predicted peak, for "feed at peak" scoring | §1.2 |
| `maturity` | days of *successful* cycles | Community stability, shift toward sanfranciscensis-like flavour | eLife |
| `hooch` | 0–1 | Grows with time since peak while starving | §3.1 |
| `spoilage` | 0–1 | Mould/pink risk; rises only when pH climbs back and food is gone for long periods at warm temps | §3.3 |
| `care_history` | ring buffer | Feeds: time vs peak, ratio, flour; used at bake | §6 |

### 8.2 Dynamics (sketch)
- **Feed** with ratio `1:r:r` and flour mix: populations scale by `1/(1+2r)` (dilution), `food = 1`, pH rises toward the flour's pH (about 6), and `hydration` and `flour_mix` update.
- **Growth**: logistic in food, temperature-dependent. Yeast rate peaks around 27 °C and LAB around 32 °C (Gänzle), each scaled by Q10-style factors. Fridge ≈ ×0.05–0.1 (unverified factor; tune so fridge neglect ≈ weeks). `rise` follows yeast CO₂ output minus collapse once `food` is low → **dome, then collapse**.
- **Acid**: `B` produces acid ∝ growth. Acetic fraction is higher when cool, stiff, whole grain and with high `AAB`. This follows the common model; §1.3 notes it is disputed, so treat the weights as tuning knobs.
- **Starter creation (days 1–7)**: start with high `G`, tiny `Y`, small `B`. `G` drives the **day 2–3 false rise**. As pH falls below ~4.5, `G` crashes → **quiet period**. `Y` only takes off once pH is around 3.5–4 → **real rise ~day 5–7**.
- **Starvation**: after `food` hits 0, `hooch` grows (counter: visible within about 12–24 h, unverified) and populations decline slowly. Acid stays high, so `spoilage` stays near 0 at first. After many days (counter ~10–14 days), LAB "kill themselves" and pH drifts up, so `spoilage` rises → **pink streak / mould** = death, unless dried flakes exist.
- **Revival**: from hooch/sluggish states, several feeds are needed. Each feed's success depends on remaining `Y`/`B`. If both are near zero, revival fails after 3–4 days, as in KA's rule.
- **Catch-up**: on each run, integrate from `last_ts` to `now` in fixed steps (e.g. 10 min). The closed-form is cheap to compute for weeks of absence. Ignore backward clock jumps.

### 8.3 Care → loaf mapping at bake time
Inputs at bake: starter state at levain time (`rise` vs peak, `Y`, `B`, acid profile, `maturity`, `AAB`), plus `care_history` statistics. Optionally add in-TUI bake decisions (bulk length, shaping care, retard yes/no, scoring angle).

| Loaf attribute | Driven by | Mapping idea |
|---|---|---|
| **Oven spring / height** | `Y` at levain time; levain fed and used near peak; maturity; proof accuracy | `height = f(Y_at_use × peak_timing_score × proof_score)`; overproof lowers height, underproof gives height with ruptures |
| **Ear** | Gluten development (bake choices) + proof accuracy + vigour + steam | Ear size from `vigour × proof_score × scoring_skill`; overfermented starter (proteases) reduces it |
| **Crumb openness** | Fermentation sufficiency (vigour × time), ripe levain, gentle shaping, hydration | Worley/CA crumb: cell size mean ∝ fermentation; variance ∝ irregularity |
| **Crumb type** | Proof outcome | Underproof → **fool's crumb** (tight + tunnels on top); overproof → tight, collapsed bottom; balanced → even open; very neglected starter → dense/gummy |
| **Crust colour** | Residual sugar (less if overproofed), bake time | Gradient position on cream → mahogany |
| **Blisters** | Cold retard chosen + vigour | Blister density from noise threshold |
| **Sourness** | Acid total and acetic fraction; long neglect gives sharp vinegar | Flavour notes text: "mild, yoghurty", "tangy", "puckering vinegar" |
| **Flavour complexity** | `maturity`, retard | Descriptive text, rarity of "complex" notes |
| **Special** | Days fed exactly at peak, streaks, rye usage | Easter-egg loaf variants (see 05) |

Overall **loaf grade** can be a weighted sum, but show *attributes*, not a single score. Bakers judge crumb, ear and crust separately (design opinion).

---

## 9. Premise check: is a 7-day bake realistic?

- **Yes, for creating a starter**: a starter commonly becomes bake-ready around day 5–7 (KA: doubling in 6–8 h by end of day 5) ([KA guide](https://www.kingarthurbaking.com/guides/sourdough/create)). But variance is large: some take two weeks or more ([KA not rising](https://www.kingarthurbaking.com/blog/2024/12/19/why-is-my-sourdough-starter-not-rising)). Real bakers would expect the **first bake at roughly 1–2 weeks** and consider the starter still maturing for weeks after (unverified as a survey result; consistent with eLife's age findings).
- **The bake itself is not instant**: levain build (4–12 h), bulk (4–12 h depending on temperature), shaping, and an optional cold retard (8–48 h, unverified range) make a real bake **~1–2 days**. A game `bake` would compress this into an interactive sequence of minutes (or offer a "real-time bake" mode).
- **Twice-daily feeding during creation** (KA days 3–7) is more demanding than a casual CLI pet. Real maintenance at room temperature is ~1×/day, or ~1×/week in the fridge (§1.3). A design that *requires* 12-hourly feeds for 7 days will feel punishing (see 05).
- **Permanent death from neglect is realistic but slow**: counter starters spoil in about 2 weeks; fridge starters survive months. Long-neglect permadeath is defensible if the game also models the fridge, which in reality is exactly how bakers handle absences.
