import { writeFileSync } from 'node:fs';
import { CASES } from './mesh-cases.mjs';
writeFileSync(process.argv[2], `${JSON.stringify(CASES)}\n`);
