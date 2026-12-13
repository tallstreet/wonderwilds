import Ajv2020 from 'ajv/dist/2020.js';
import addFormats from 'ajv-formats';
import schema from '../../../contracts/schemas/v1.json';
import type { ClubCommand, ClubSnapshot } from '../../../contracts/generated/contracts.ts';

const ajv = new Ajv2020({ allErrors: false, strict: true });
addFormats(ajv);
ajv.addSchema(schema);
const snapshotValidator = ajv.compile({ $ref: `${schema.$id}#/$defs/ClubSnapshot` });
const commandValidator = ajv.compile({ $ref: `${schema.$id}#/$defs/ClubCommand` });

export function isClubSnapshot(value: unknown): value is ClubSnapshot {
  return snapshotValidator(value);
}
export function isClubCommand(value: unknown): value is ClubCommand {
  return commandValidator(value);
}
