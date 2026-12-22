import assert from 'node:assert/strict'
import test from 'node:test'
import { uploadFamily, uploadId } from '../../src/neu/kern/eigene-schriften.ts'

const ID = '01a29f4d-3813-7710-b0df-26f67808d45d'

test('upload font: only a valid id counts', () => {
  assert.equal(uploadId(`upload:${ID}`), ID)
  assert.equal(uploadId('heros'), null)
  assert.equal(uploadId("upload:x'; background:url(//evil)"), null)
  assert.equal(uploadFamily(ID), `blossom-upload-${ID}`)
})
