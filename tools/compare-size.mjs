// Compare the current production build with a saved JSON size report or HTML page.
import {readFileSync} from 'node:fs';
import {extname, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';

const root = new URL('..', import.meta.url).pathname;

function parseReport(text, label) {
  let report;
  try {
    report = JSON.parse(text);
  } catch (error) {
    throw new Error(`${label} is not valid JSON: ${error.message}`);
  }
  if (!report || typeof report !== 'object' || Array.isArray(report) ||
      !Number.isSafeInteger(report['index.html']?.raw) || report['index.html'].raw < 0) {
    throw new Error(`${label} is not a size report (missing a valid "index.html" byte count)`);
  }
  for (const [name, sizes] of Object.entries(report)) {
    if (!sizes || !Number.isSafeInteger(sizes.raw) || sizes.raw < 0 ||
        !Number.isSafeInteger(sizes.packed) || sizes.packed < 0) {
      throw new Error(`${label} has invalid size data for "${name}"`);
    }
  }
  return {htmlBytes: report['index.html'].raw, components: report};
}

export function readBaseline(path) {
  const bytes = readFileSync(path);
  if (extname(path).toLowerCase() === '.html') {
    const text = bytes.toString('utf8');
    if (!/^\s*<!doctype\s+html\b/i.test(text) || !/<plaintext\b/i.test(text)) {
      throw new Error(`${path} is not a packed game HTML page`);
    }
    return {htmlBytes: bytes.length, components: null};
  }
  return parseReport(bytes.toString('utf8'), path);
}

export function readCurrentReport(reportPath, htmlPath) {
  const report = parseReport(readFileSync(reportPath, 'utf8'), reportPath);
  return {...report, htmlBytes: readFileSync(htmlPath).length};
}

const signed = (delta) => delta > 0 ? `+${delta}` : String(delta);

export function formatComparison(baseline, current) {
  const lines = [`index.html  ${baseline.htmlBytes} -> ${current.htmlBytes} (${signed(current.htmlBytes - baseline.htmlBytes)} B)`];
  if (baseline.components && current.components) {
    for (const [name, oldSizes] of Object.entries(baseline.components)) {
      if (name === 'index.html' || !current.components[name]) continue;
      const newSizes = current.components[name];
      lines.push(`${name} raw      ${oldSizes.raw} -> ${newSizes.raw} (${signed(newSizes.raw - oldSizes.raw)} B)`);
      lines.push(`${name} packed  ${oldSizes.packed} -> ${newSizes.packed} (${signed(newSizes.packed - oldSizes.packed)} B)`);
    }
  }
  lines.push('Component measurements are diagnostic; only index.html bytes determine the final delta.');
  return lines.join('\n');
}

function main() {
  const baselinePath = process.argv[2];
  const architecture = process.argv[3] === '--architecture';
  if (!baselinePath || process.argv.length !== (architecture ? 4 : 3)) {
    console.error('Usage: npm run compare-size -- <baseline.json|baseline.html> [--architecture]');
    process.exitCode = 1;
    return;
  }
  try {
    const baseline = readBaseline(resolve(process.cwd(), baselinePath));
    const current = readCurrentReport(`${root}dist/size.json`, `${root}dist/index.html`);
    console.log(formatComparison(baseline, current));
    if (architecture && current.htmlBytes - baseline.htmlBytes > 100) {
      console.warn('Architecture review: growth exceeds +100 B. Explain the cost, report a measured optimization attempt and justify the remaining growth.');
    }
  } catch (error) {
    console.error(`Cannot compare sizes: ${error.message}`);
    process.exitCode = 1;
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main();
