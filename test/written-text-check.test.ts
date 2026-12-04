import { test } from 'node:test';
import assert from 'node:assert/strict';
import { checkWrittenTexts } from '../src/orders/edit-mode.ts';

const box = (elementId: string, text: string, height: number) => ({ elementId, locatorId: elementId, page: 2, section: 2, top: 0, text, height });

test('flags text that grew taller than the sample and text that did not land', () => {
  const before = [box('LBnames', 'Anh Thu & Cong Giang', 141), box('LBdate', '16.12.2026', 60), box('LBvenue', 'Hoang Gia 2', 50), box('LBkeep', 'Save the date', 40)];
  const after = [box('LBnames', 'Đám cưới của \nNguyễn Thị Phương Loan Hoàng Anh & Trần Trường Giang', 217), box('LBdate', '19.12.2026', 60), box('LBvenue', 'Hoang Gia 2', 50), box('LBkeep', 'Save the date', 40)];
  const issues = checkWrittenTexts(before, after, {
    LBnames: 'Đám cưới của \nNguyễn Thị Phương Loan Hoàng Anh & Trần Trường Giang',
    LBdate: '19.12.2026',
    LBvenue: 'Trung tâm tiệc cưới Phú Gia',
  });
  assert.equal(issues.length, 2);
  assert.match(issues[0], /Trang 2: .*dài hơn chữ mẫu, khung chữ cao gấp 1\.5 lần/);
  assert.match(issues[1], /không điền được, vẫn đang là "Hoang Gia 2"/);
});

test('small rounding growth and boxes not written are ignored', () => {
  const before = [box('A', 'x', 100), box('B', 'y', 100)];
  const after = [box('A', 'xx', 110), box('B', 'changed by hand', 300)];
  assert.deepEqual(checkWrittenTexts(before, after, { A: 'xx' }), []);
});
