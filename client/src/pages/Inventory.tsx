import { useState, useEffect } from 'react';
import { useNavigate } from 'react-router-dom';
import { AlertTriangle, RefreshCw, SlidersHorizontal, CalendarClock, Plus, Trash2, Percent } from 'lucide-react';
import { VStack } from '@astryxdesign/core/VStack';
import { HStack } from '@astryxdesign/core/HStack';
import { Card } from '@astryxdesign/core/Card';
import { Text } from '@astryxdesign/core/Text';
import { Button } from '@astryxdesign/core/Button';
import { IconButton } from '@astryxdesign/core/IconButton';
import { Badge } from '@astryxdesign/core/Badge';
import { TabList, Tab } from '@astryxdesign/core/TabList';
import { SegmentedControl, SegmentedControlItem } from '@astryxdesign/core/SegmentedControl';
import { Table, TableHeader, TableHeaderCell, TableBody, TableRow, TableCell } from '@astryxdesign/core/Table';
import { ScrollableArea } from '@astryxdesign/core/ScrollableArea';
import { Selector } from '@astryxdesign/core/Selector';
import { NumberInput } from '@astryxdesign/core/NumberInput';
import { TextInput } from '@astryxdesign/core/TextInput';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { useMediaQuery } from '@astryxdesign/core/hooks';
import api from '../lib/axios';
import HasPermission from '../components/HasPermission';
import Modal from '../components/Modal';
import { useToast } from '../components/Toast';
import PageHeader from '../components/PageHeader';

interface Product {
    id: number;
    name: string;
    sku: string | null;
    stock: number;
    minStock: number;
    price: string;
    category: { name: string; color: string } | null;
}

interface StockMovement {
    id: number;
    type: string;
    quantity: number;
    reason: string | null;
    reference: string | null;
    createdAt: string;
    product: { name: string; sku: string | null } | null;
    user: { name: string } | null;
}

const TYPE_VARIANTS: Record<string, 'success' | 'error' | 'info' | 'warning' | 'neutral'> = {
    IN: 'success',
    OUT: 'error',
    ADJUSTMENT: 'info',
    SALE: 'neutral',
    REFUND: 'warning',
};

const Inventory = () => {
    const toast = useToast();
    const navigate = useNavigate();
    const isMobile = useMediaQuery('(max-width: 768px)');
    const [tab, setTab] = useState<'lowstock' | 'expiry' | 'movements'>('lowstock');
    const [lowStock, setLowStock] = useState<Product[]>([]);
    const [movements, setMovements] = useState<StockMovement[]>([]);
    const [batches, setBatches] = useState<any[]>([]);
    const [expiringAlertCount, setExpiringAlertCount] = useState(0);
    const [showAdjust, setShowAdjust] = useState(false);
    const [showBatchModal, setShowBatchModal] = useState(false);
    const [products, setProducts] = useState<Product[]>([]);
    const [adjustForm, setAdjustForm] = useState({
        productId: '',
        type: 'IN',
        quantity: 1,
        reason: '',
        expiryDate: '',
        batchNumber: '',
    });
    const [batchForm, setBatchForm] = useState({
        productId: '',
        quantity: 10,
        expiryDate: '',
        batchNumber: '',
        notes: '',
    });

    useEffect(() => { fetchData(); }, [tab]);

    const fetchData = async () => {
        try {
            const [lowRes, batchRes, pRes] = await Promise.all([
                api.get('/stock-movements/low-stock'),
                api.get('/stock-movements/batches'),
                api.get('/products'),
            ]);
            setLowStock(Array.isArray(lowRes.data) ? lowRes.data : []);
            const batchList = Array.isArray(batchRes.data?.batches) ? batchRes.data.batches : [];
            setBatches(batchList);
            const sum = batchRes.data?.summary;
            setExpiringAlertCount((sum?.expiredCount || 0) + (sum?.criticalCount || 0) + (sum?.warningCount || 0));
            setProducts(Array.isArray(pRes.data) ? pRes.data : []);

            if (tab === 'movements') {
                const r = await api.get('/stock-movements');
                setMovements(Array.isArray(r.data) ? r.data : []);
            }
        } catch (e: any) {
            toast.error(e?.response?.data?.message || e?.message || 'Gagal memuat data inventaris');
        }
    };

    const handleAdjust = async (e: React.FormEvent) => {
        e.preventDefault();
        try {
            await api.post('/stock-movements', {
                productId: Number(adjustForm.productId),
                type: adjustForm.type,
                quantity: Number(adjustForm.quantity),
                reason: adjustForm.reason,
                expiryDate: adjustForm.type === 'IN' && adjustForm.expiryDate ? adjustForm.expiryDate : undefined,
                batchNumber: adjustForm.type === 'IN' && adjustForm.batchNumber ? adjustForm.batchNumber : undefined,
            });
            toast.success('Stok berhasil disesuaikan');
            setShowAdjust(false);
            setAdjustForm({ productId: '', type: 'IN', quantity: 1, reason: '', expiryDate: '', batchNumber: '' });
            fetchData();
        } catch (e: any) {
            toast.error(e.response?.data?.message || 'Gagal menyesuaikan stok');
        }
    };

    const handleCreateBatch = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!batchForm.productId || !batchForm.expiryDate) {
            return toast.error('Pilih produk & isi tanggal kedaluwarsa');
        }
        try {
            await api.post('/stock-movements/batches', {
                productId: Number(batchForm.productId),
                quantity: Number(batchForm.quantity) || 1,
                expiryDate: batchForm.expiryDate,
                batchNumber: batchForm.batchNumber || undefined,
                notes: batchForm.notes || undefined,
            });
            toast.success('Batch kedaluwarsa berhasil dicatat');
            setShowBatchModal(false);
            setBatchForm({ productId: '', quantity: 10, expiryDate: '', batchNumber: '', notes: '' });
            fetchData();
        } catch (e: any) {
            toast.error(e.response?.data?.message || 'Gagal mencatat batch');
        }
    };

    const handleDeleteBatch = async (id: number) => {
        if (!confirm('Hapus catatan batch kedaluwarsa ini?')) return;
        try {
            await api.delete(`/stock-movements/batches/${id}`);
            toast.success('Batch dihapus');
            fetchData();
        } catch (e: any) {
            toast.error(e.response?.data?.message || 'Gagal menghapus batch');
        }
    };

    return (
        <VStack gap={4} width="100%">
            {/* Unified Page Header Pattern */}
            <PageHeader
                title="Inventaris & Manajemen Stok"
                subtitle="Pantau stok menipis, peringatan habis, dan riwayat penyesuaian opname stok"
                actions={
                    <HasPermission permission={['stock.in_out', 'stock.opname']}>
                        <Button
                            variant="primary"
                            label="Sesuaikan Stok"
                            icon={<SlidersHorizontal size={16} />}
                            onClick={() => setShowAdjust(true)}
                            width={isMobile ? '100%' : undefined}
                        />
                    </HasPermission>
                }
            />

            <div style={{ display: 'flex', flexDirection: isMobile ? 'column' : 'row', justifyContent: 'space-between', alignItems: isMobile ? 'stretch' : 'center', gap: 10, width: '100%' }}>
                {isMobile ? (
                    <SegmentedControl
                        label="Tab manajemen stok"
                        value={tab}
                        onChange={(v) => setTab(v as 'lowstock' | 'expiry' | 'movements')}
                        size="sm"
                        layout="fill"
                        style={{ width: '100%' }}
                    >
                        <SegmentedControlItem value="lowstock" label={`Stok (${lowStock.length})`} />
                        <SegmentedControlItem value="expiry" label={`Expired (${expiringAlertCount})`} />
                        <SegmentedControlItem value="movements" label="Riwayat" />
                    </SegmentedControl>
                ) : (
                    <TabList value={tab} onChange={(v) => setTab(v as 'lowstock' | 'expiry' | 'movements')} overflow="visible">
                        <Tab
                            value="lowstock"
                            label="Stok Rendah"
                            icon={<AlertTriangle size={15} />}
                            endContent={<Badge variant={lowStock.length > 0 ? 'warning' : 'neutral'} label={lowStock.length} />}
                        />
                        <Tab
                            value="expiry"
                            label="Kedaluwarsa (FEFO)"
                            icon={<CalendarClock size={15} />}
                            endContent={<Badge variant={expiringAlertCount > 0 ? 'error' : 'neutral'} label={expiringAlertCount} />}
                        />
                        <Tab
                            value="movements"
                            label="Riwayat Pergerakan"
                            icon={<RefreshCw size={15} />}
                        />
                    </TabList>
                )}
            </div>

            {tab === 'expiry' ? (
                <VStack gap={3} width="100%">
                    <div
                        style={{
                            display: 'flex',
                            flexDirection: isMobile ? 'column' : 'row',
                            justifyContent: 'space-between',
                            alignItems: isMobile ? 'stretch' : 'center',
                            gap: 8,
                            width: '100%',
                        }}
                    >
                        <Text size="xsm" color="secondary">
                            Otomatis terpotong dari batch paling cepat kedaluwarsa (FEFO) setiap transaksi kasir.
                        </Text>
                        <Button
                            variant="secondary"
                            size="sm"
                            label="Catat Batch Expired"
                            icon={<Plus size={14} />}
                            width={isMobile ? '100%' : undefined}
                            onClick={() => setShowBatchModal(true)}
                        />
                    </div>
                    {batches.length > 0 ? (
                        <VStack gap={2} width="100%">
                            {batches.map((b) => (
                                <Card key={b.id} padding={3} elevation="none" style={{ width: '100%' }}>
                                    <HStack justify="between" align="center" gap={2} wrap="wrap">
                                        <VStack gap={0.5}>
                                            <HStack gap={2} align="center" wrap="wrap">
                                                <Text size="sm" weight="bold">{b.product?.name}</Text>
                                                <Badge
                                                    variant={
                                                        b.severity === 'EXPIRED' || b.severity === 'CRITICAL'
                                                            ? 'error'
                                                            : b.severity === 'WARNING'
                                                            ? 'warning'
                                                            : 'success'
                                                    }
                                                    label={
                                                        b.daysLeft < 0
                                                            ? `Expired (${Math.abs(b.daysLeft)}h lalu)`
                                                            : b.daysLeft === 0
                                                            ? 'Expired Hari Ini!'
                                                            : `${b.daysLeft} hari lagi`
                                                    }
                                                />
                                            </HStack>
                                            <Text size="xsm" color="secondary">
                                                Exp: <strong>{b.expiryDate}</strong> · Sisa: <strong>{b.remainingQuantity}</strong> / {b.quantity} pcs
                                                {b.batchNumber ? ` · Batch ${b.batchNumber}` : ''}
                                            </Text>
                                        </VStack>
                                        <HStack gap={1.5} align="center">
                                            {b.daysLeft <= 30 && (
                                                <Button
                                                    variant="secondary"
                                                    size="sm"
                                                    label="Cuci Gudang"
                                                    icon={<Percent size={13} />}
                                                    onClick={() => navigate('/discounts')}
                                                />
                                            )}
                                            <IconButton
                                                variant="ghost"
                                                size="sm"
                                                label="Hapus batch"
                                                icon={<Trash2 size={15} />}
                                                onClick={() => handleDeleteBatch(b.id)}
                                            />
                                        </HStack>
                                    </HStack>
                                </Card>
                            ))}
                        </VStack>
                    ) : (
                        <Card padding={6} elevation="none">
                            <EmptyState
                                title="Belum ada batch kedaluwarsa tercatat"
                                description="Catat tanggal kadaluarsa saat input Stok Masuk, Purchase Order, atau lewat tombol 'Catat Batch Expired' di atas."
                                isCompact
                            />
                        </Card>
                    )}
                </VStack>
            ) : tab === 'lowstock' ? (
                lowStock.length > 0 ? (
                    isMobile ? (
                        <VStack gap={2}>
                            {lowStock.map((p) => (
                                <Card key={p.id} padding={3} elevation="none">
                                    <HStack justify="between" align="center">
                                        <VStack gap={0.5}>
                                            <Text size="sm" weight="semibold">{p.name}</Text>
                                            <Text size="xsm" color="secondary">{p.category?.name || 'Umum'} · {p.sku || 'No SKU'}</Text>
                                        </VStack>
                                        <HStack gap={2} align="center">
                                            <VStack align="end" gap={0}>
                                                <Text size="sm" weight="bold" hasTabularNumbers>Stok: {p.stock}</Text>
                                                <Text size="2xs" color="secondary">Min: {p.minStock}</Text>
                                            </VStack>
                                            <Badge variant={p.stock === 0 ? 'error' : 'warning'} label={p.stock === 0 ? 'Habis' : 'Menipis'} />
                                        </HStack>
                                    </HStack>
                                </Card>
                            ))}
                        </VStack>
                    ) : (
                        <Card padding={0} elevation="none">
                            <ScrollableArea label="Tabel data">
                                <Table density="balanced" dividers="rows" hasHover>
                                    <TableHeader>
                                        <TableRow>
                                            <TableHeaderCell>Produk</TableHeaderCell>
                                            <TableHeaderCell>Kategori</TableHeaderCell>
                                            <TableHeaderCell style={{ textAlign: 'right' }}>Stok Saat Ini</TableHeaderCell>
                                            <TableHeaderCell style={{ textAlign: 'right' }}>Min. Stok</TableHeaderCell>
                                            <TableHeaderCell>Status</TableHeaderCell>
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {lowStock.map((p) => (
                                            <TableRow key={p.id}>
                                                <TableCell>
                                                    <VStack gap={0} className="pos-table-truncate">
                                                        <Text size="sm" weight="semibold" maxLines={1}>{p.name}</Text>
                                                        {p.sku && <Text size="xsm" color="secondary">{p.sku}</Text>}
                                                    </VStack>
                                                </TableCell>
                                                <TableCell><Text size="sm" color="secondary">{p.category?.name || '-'}</Text></TableCell>
                                                <TableCell style={{ textAlign: 'right' }}><span className="pos-table-num-cell">{p.stock}</span></TableCell>
                                                <TableCell style={{ textAlign: 'right' }}><span className="pos-table-num-cell" style={{ color: '#71717a' }}>{p.minStock}</span></TableCell>
                                                <TableCell>
                                                    <Badge variant={p.stock === 0 ? 'error' : 'warning'} label={p.stock === 0 ? 'Habis' : 'Menipis'} />
                                                </TableCell>
                                            </TableRow>
                                        ))}
                                    </TableBody>
                                </Table>
                            </ScrollableArea>
                        </Card>
                    )
                ) : (
                    <Card padding={6} elevation="none">
                        <EmptyState
                            title="Semua stok aman"
                            description="Tidak ada produk dengan stok di bawah batas minimum."
                            isCompact
                        />
                    </Card>
                )
            ) : movements.length > 0 ? (
                isMobile ? (
                    <VStack gap={2}>
                        {movements.map((m) => (
                            <Card key={m.id} padding={3} elevation="none">
                                <VStack gap={1.5}>
                                    <HStack justify="between" align="center">
                                        <Text size="sm" weight="semibold">{m.product?.name || '-'}</Text>
                                        <Badge variant={TYPE_VARIANTS[m.type] || 'neutral'} label={m.type} />
                                    </HStack>
                                    <HStack justify="between" align="center">
                                        <Text size="xsm" color="secondary">
                                            {new Date(m.createdAt).toLocaleString('id-ID', { dateStyle: 'short', timeStyle: 'short' })} · {m.user?.name || 'Sistem'}
                                        </Text>
                                        <Text size="sm" weight="bold" hasTabularNumbers style={{ color: m.type === 'IN' || m.type === 'REFUND' ? '#16a34a' : '#dc2626' }}>
                                            {m.type === 'IN' || m.type === 'REFUND' ? `+${m.quantity}` : m.quantity}
                                        </Text>
                                    </HStack>
                                    {m.reason && (
                                        <Text size="xsm" color="secondary">Alasan: {m.reason}</Text>
                                    )}
                                </VStack>
                            </Card>
                        ))}
                    </VStack>
                ) : (
                    <Card padding={0} elevation="none">
                        <ScrollableArea label="Tabel data">
                            <Table density="balanced" dividers="rows" hasHover>
                                <TableHeader>
                                    <TableRow>
                                        <TableHeaderCell>Waktu</TableHeaderCell>
                                        <TableHeaderCell>Produk</TableHeaderCell>
                                        <TableHeaderCell>Tipe</TableHeaderCell>
                                        <TableHeaderCell style={{ textAlign: 'right' }}>Jumlah</TableHeaderCell>
                                        <TableHeaderCell>Alasan</TableHeaderCell>
                                        <TableHeaderCell>Petugas</TableHeaderCell>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {movements.map((m) => (
                                        <TableRow key={m.id}>
                                            <TableCell>
                                                <Text size="xsm" color="secondary">
                                                    {new Date(m.createdAt).toLocaleString('id-ID', { dateStyle: 'short', timeStyle: 'short' })}
                                                </Text>
                                            </TableCell>
                                            <TableCell className="pos-table-truncate"><Text size="sm" weight="medium" maxLines={1}>{m.product?.name || '-'}</Text></TableCell>
                                            <TableCell>
                                                <Badge variant={TYPE_VARIANTS[m.type] || 'neutral'} label={m.type} />
                                            </TableCell>
                                            <TableCell style={{ textAlign: 'right' }}>
                                                <span className="pos-table-num-cell" style={{ color: m.type === 'IN' || m.type === 'REFUND' ? '#059669' : '#e11d48' }}>
                                                    {m.type === 'IN' || m.type === 'REFUND' ? `+${m.quantity}` : m.quantity}
                                                </span>
                                            </TableCell>
                                            <TableCell className="pos-table-truncate"><Text size="sm" color="secondary" maxLines={1}>{m.reason || m.reference || '-'}</Text></TableCell>
                                            <TableCell><Text size="sm" color="secondary">{m.user?.name || 'Sistem'}</Text></TableCell>
                                        </TableRow>
                                    ))}
                                </TableBody>
                            </Table>
                        </ScrollableArea>
                    </Card>
                )
            ) : (
                <Card padding={6} elevation="none">
                    <EmptyState title="Belum ada pergerakan stok" isCompact />
                </Card>
            )}

            <Modal isOpen={showAdjust} onClose={() => setShowAdjust(false)} title="Penyesuaian Stok">
                <form onSubmit={handleAdjust}>
                    <VStack gap={4}>
                        <Selector
                            label="Pilih Produk"
                            options={products.map((p) => ({ value: String(p.id), label: `${p.name} (Stok: ${p.stock})` }))}
                            value={adjustForm.productId}
                            onChange={(v) => setAdjustForm({ ...adjustForm, productId: v })}
                            hasSearch
                            isRequired
                        />
                        <Selector
                            label="Tipe Pergerakan"
                            options={[
                                { value: 'IN', label: 'Stok Masuk (IN)' },
                                { value: 'OUT', label: 'Stok Keluar (OUT)' },
                                { value: 'ADJUSTMENT', label: 'Opname / Penyesuaian (ADJUSTMENT)' },
                            ]}
                            value={adjustForm.type}
                            onChange={(v) => setAdjustForm({ ...adjustForm, type: v })}
                        />
                        <NumberInput
                            label="Jumlah"
                            value={adjustForm.quantity}
                            onChange={(v) => setAdjustForm({ ...adjustForm, quantity: v || 0 })}
                            min={1}
                            isIntegerOnly
                            isRequired
                        />
                        <TextInput
                            label="Catatan / Alasan"
                            placeholder="Contoh: Restock supplier"
                            value={adjustForm.reason}
                            onChange={(v) => setAdjustForm({ ...adjustForm, reason: v })}
                        />
                        {adjustForm.type === 'IN' && (
                            <>
                                <div style={{ display: 'flex', flexDirection: 'column', gap: 4, width: '100%' }}>
                                    <label style={{ fontSize: 13, fontWeight: 500, color: '#18181b' }}>
                                        Tanggal Kedaluwarsa (Opsional — untuk FEFO)
                                    </label>
                                    <input
                                        type="date"
                                        value={adjustForm.expiryDate}
                                        onChange={(e) => setAdjustForm({ ...adjustForm, expiryDate: e.target.value })}
                                        style={{ height: 38, padding: '0 12px', borderRadius: 8, border: '1px solid #d4d4d8', fontSize: 13.5, width: '100%', boxSizing: 'border-box' }}
                                    />
                                </div>
                                <TextInput
                                    label="Nomor Batch / Lot (Opsional)"
                                    placeholder="Contoh: LOT-2026-11"
                                    value={adjustForm.batchNumber}
                                    onChange={(v) => setAdjustForm({ ...adjustForm, batchNumber: v })}
                                />
                            </>
                        )}
                        <HStack justify="end" gap={2}>
                            <Button variant="secondary" label="Batal" onClick={() => setShowAdjust(false)} />
                            <Button type="submit" variant="primary" label="Simpan" />
                        </HStack>
                    </VStack>
                </form>
            </Modal>

            <Modal isOpen={showBatchModal} onClose={() => setShowBatchModal(false)} title="Catat Batch Kedaluwarsa (FEFO)">
                <form onSubmit={handleCreateBatch}>
                    <VStack gap={3}>
                        <Selector
                            label="Pilih Produk"
                            options={products.map((p) => ({ value: String(p.id), label: `${p.name} (Stok: ${p.stock})` }))}
                            value={batchForm.productId}
                            onChange={(v) => setBatchForm({ ...batchForm, productId: v })}
                            hasSearch
                            isRequired
                        />
                        <NumberInput
                            label="Jumlah Item di Batch"
                            value={batchForm.quantity}
                            onChange={(v) => setBatchForm({ ...batchForm, quantity: v || 1 })}
                            min={1}
                            isIntegerOnly
                            isRequired
                        />
                        <div style={{ display: 'flex', flexDirection: 'column', gap: 4, width: '100%' }}>
                            <label style={{ fontSize: 13, fontWeight: 500, color: '#18181b' }}>Tanggal Kedaluwarsa *</label>
                            <input
                                type="date"
                                required
                                value={batchForm.expiryDate}
                                onChange={(e) => setBatchForm({ ...batchForm, expiryDate: e.target.value })}
                                style={{ height: 38, padding: '0 12px', borderRadius: 8, border: '1px solid #d4d4d8', fontSize: 13.5, width: '100%', boxSizing: 'border-box' }}
                            />
                        </div>
                        <TextInput
                            label="Kode Batch (Opsional)"
                            placeholder="LOT-01"
                            value={batchForm.batchNumber}
                            onChange={(v) => setBatchForm({ ...batchForm, batchNumber: v })}
                        />
                        <HStack justify="end" gap={2}>
                            <Button type="button" variant="secondary" label="Batal" onClick={() => setShowBatchModal(false)} />
                            <Button type="submit" variant="primary" label="Simpan Batch" />
                        </HStack>
                    </VStack>
                </form>
            </Modal>
        </VStack>
    );
};

export default Inventory;
