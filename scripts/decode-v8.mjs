import { readFileSync } from 'node:fs'
import { deserialize } from 'node:v8'

process.stdout.write(JSON.stringify(deserialize(readFileSync(0))))
