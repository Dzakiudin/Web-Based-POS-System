import { useEffect, useState } from 'react';
import {
    Truck,
    Plus,
    PackageCheck,
    XCircle,
    Pencil,
    Trash2,
    Phone,
    MapPin,
    MessageCircle,
    ClipboardList,
} from 'lucide-react';
import { Card } from '@astryxdesign/core/Card';
import { Button } from '@astryxdesign/core/Button';
import { IconButton } from '@astryxdesign/core/IconButton';
import { Badge } from '@astryxdesign/core/Badge';
import { VStack } from '@astryxdesign/core/VStack';
import { HStack } from '@astryxdesign/core/HStack';
import { Grid } from '@astryxdesign/core/Grid';
import { Text } from '@astryxdesign/core/Text';
import { TextInput } from '@astryxdesign/core/TextInput';
import { Selector } from '@astryxdesign/core/Selector';
import { Switch } from '@astryxdesign/core/Switch';
import { TabList, Tab } from '@astryxdesign/core/TabList';
import { SegmentedControl, SegmentedControlItem } from '@astryxdesign/core/SegmentedControl';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { useMediaQuery } from '@astryxdesign/core/hooks';
import PageHeader from '../components/PageHeader';
import Modal from '../components/Modal';
import { useToast } from '../components/Toast';
import api from '../lib/axios';

interface PoItemDraft {
    productId: string;
    quantity: number;
    unitCost: number;
    expiryDate: string;
    batchNumber: string;
}

const Suppliers = () => {
    const isMobile = useMediaQuery('(max-width: 768px)');
    const toast = useToast();

    const [tab, setTab] = useState<'po' | 'suppliers'>('po');
    const [suppliers, setSuppliers] = useState<any[]>([]);
    const [pos, setPos] = useState<any[]>([]);
    const [products, setProducts] = useState<any[]>([]);
    const [loading, setLoading] = useState(true);

    // Supplier Modal
    const [showSupplierModal, setShowSupplierModal] = useState(false);
    const [editingSupplier, setEditingSupplier] = useState<any>(null);
    const [supForm, setSupForm] = useState({ name: '', phone: '', email: '', address: '', notes: '' });

    // PO Modal
    const [showPoModal, setShowPoModal] = useState(false);
    const [poForm, setPoForm] = useState<{
        supplierId: string;
        notes: string;
        receiveImmediately: boolean;
        items: PoItemDraft[];
    }>({
        supplierId: '',
        notes: '',
        receiveImmediately: true,
        items: [{ productId: '', quantity: 10, unitCost: 0, expiryDate: '', batchNumber: '' }],
    });

    const fetchAll = async () => {
        setLoading(true);
        try {
            const [sRes, poRes, pRes] = await Promise.all([
                api.get('/suppliers'),
                api.get('/suppliers/purchase-orders'),
                api.get('/products'),
            ]);
            setSuppliers(Array.isArray(sRes.data) ? sRes.data : []);
            setPos(Array.isArray(poRes.data) ? poRes.data : []);
            setProducts(Array.isArray(pRes.data) ? pRes.data : []);
        } catch (err) {
            console.error(err);
        } finally {
            setLoading(false);
        }
    };

    useEffect(() => {
        fetchAll();
    }, []);

    const handleSaveSupplier = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!supForm.name.trim()) return toast.error('Nama supplier wajib diisi');
        try {
            if (editingSupplier) {
                await api.put(`/suppliers/${editingSupplier.id}`, supForm);
                toast.success('Supplier berhasil diperbarui');
            } else {
                await api.post('/suppliers', supForm);
                toast.success('Supplier berhasil ditambahkan');
            }
            setShowSupplierModal(false);
            setEditingSupplier(null);
            setSupForm({ name: '', phone: '', email: '', address: '', notes: '' });
            fetchAll();
        } catch (e: any) {
            toast.error(e.response?.data?.message || 'Gagal menyimpan supplier');
        }
    };

    const handleDeleteSupplier = async (id: number) => {
        if (!confirm('Nonaktifkan supplier ini?')) return;
        try {
            await api.delete(`/suppliers/${id}`);
            toast.success('Supplier dinonaktifkan');
            fetchAll();
        } catch (e: any) {
            toast.error(e.response?.data?.message || 'Gagal menghapus supplier');
        }
    };

    const handleCreatePo = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!poForm.supplierId) return toast.error('Pilih supplier terlebih dahulu');
        const validItems = poForm.items.filter((it) => it.productId && it.quantity > 0);
        if (validItems.length === 0) return toast.error('Tambahkan minimal 1 item kulakan');

        try {
            const res = await api.post('/suppliers/purchase-orders', {
                supplierId: Number(poForm.supplierId),
                notes: poForm.notes,
                receiveImmediately: poForm.receiveImmediately,
                items: validItems.map((it) => ({
                    productId: Number(it.productId),
                    quantity: Number(it.quantity),
                    unitCost: Number(it.unitCost) || 0,
                    expiryDate: it.expiryDate || undefined,
                    batchNumber: it.batchNumber || undefined,
                })),
            });
            toast.success(res.data?.message || 'PO berhasil dibuat');
            setShowPoModal(false);
            setPoForm({
                supplierId: '',
                notes: '',
                receiveImmediately: true,
                items: [{ productId: '', quantity: 10, unitCost: 0, expiryDate: '', batchNumber: '' }],
            });
            fetchAll();
        } catch (e: any) {
            toast.error(e.response?.data?.message || 'Gagal membuat PO');
        }
    };

    const handleReceivePo = async (poId: number) => {
        if (!confirm('Terima barang PO ini? Stok dan HPP rata-rata produk akan otomatis diperbarui.')) return;
        try {
            const res = await api.post(`/suppliers/purchase-orders/${poId}/receive`);
            toast.success(res.data?.message || 'Barang diterima');
            fetchAll();
        } catch (e: any) {
            toast.error(e.response?.data?.message || 'Gagal menerima PO');
        }
    };

    const handleCancelPo = async (poId: number) => {
        if (!confirm('Batalkan PO ini?')) return;
        try {
            await api.post(`/suppliers/purchase-orders/${poId}/cancel`);
            toast.success('PO dibatalkan');
            fetchAll();
        } catch (e: any) {
            toast.error(e.response?.data?.message || 'Gagal membatalkan PO');
        }
    };

    const openWhatsappPo = (po: any) => {
        const rawPhone = String(po.supplier?.phone || '').replace(/[^0-9]/g, '');
        const waPhone = rawPhone.startsWith('0') ? `62${rawPhone.slice(1)}` : rawPhone;
        const lines = (po.items || [])
            .map((it: any, i: number) => `${i + 1}. ${it.productName} x ${it.quantity} pcs (@ Rp ${Number(it.unitCost).toLocaleString('id-ID')})`)
            .join('\n');
        const msg = `Halo ${po.supplier?.name},\nBerikut pesanan kulakan (${po.poNumber}):\n\n${lines}\n\nTotal estimasi: Rp ${Number(po.totalAmount).toLocaleString('id-ID')}\nTerima kasih.`;
        window.open(`https://wa.me/${waPhone}?text=${encodeURIComponent(msg)}`, '_blank', 'noopener,noreferrer');
    };

    const supplierOptions = [
        { value: '', label: 'Pilih Supplier...' },
        ...suppliers.map((s) => ({ value: String(s.id), label: s.name })),
    ];

    const productOptions = [
        { value: '', label: 'Pilih Produk...' },
        ...products.map((p) => ({
            value: String(p.id),
            label: `${p.name} (Stok: ${p.stock})`,
        })),
    ];

    const poTotal = poForm.items.reduce((sum, it) => sum + (Number(it.quantity) || 0) * (Number(it.unitCost) || 0), 0);

    return (
        <VStack gap={4} width="100%">
            <PageHeader
                title="Supplier & Purchase Order (PO)"
                subtitle="Kelola daftar agen/distributor, kulakan barang, pembaruan HPP rata-rata otomatis, dan tanggal kadaluarsa batch"
                badge={<Badge variant="neutral" label={`${suppliers.length} Supplier`} />}
                actions={
                    <Button
                        variant="primary"
                        label={tab === 'po' ? 'Buat Purchase Order' : 'Tambah Supplier'}
                        icon={<Plus size={16} />}
                        width={isMobile ? '100%' : undefined}
                        onClick={() => {
                            if (tab === 'po') {
                                if (suppliers.length === 0) {
                                    toast.info('Tambahkan minimal 1 supplier terlebih dahulu');
                                    setTab('suppliers');
                                    setShowSupplierModal(true);
                                } else {
                                    setShowPoModal(true);
                                }
                            } else {
                                setEditingSupplier(null);
                                setSupForm({ name: '', phone: '', email: '', address: '', notes: '' });
                                setShowSupplierModal(true);
                            }
                        }}
                    />
                }
            />

            {isMobile ? (
                <SegmentedControl
                    label="Tab supplier dan PO"
                    value={tab}
                    onChange={(v) => setTab(v as 'po' | 'suppliers')}
                    size="sm"
                    layout="fill"
                    style={{ width: '100%' }}
                >
                    <SegmentedControlItem value="po" label={`Order PO (${pos.length})`} />
                    <SegmentedControlItem value="suppliers" label={`Supplier (${suppliers.length})`} />
                </SegmentedControl>
            ) : (
                <TabList value={tab} onChange={(v) => setTab(v as any)} overflow="visible">
                    <Tab
                        value="po"
                        label="Purchase Order (PO)"
                        icon={<ClipboardList size={15} />}
                        endContent={<Badge variant="neutral" label={pos.length} />}
                    />
                    <Tab
                        value="suppliers"
                        label="Daftar Supplier"
                        icon={<Truck size={15} />}
                        endContent={<Badge variant="neutral" label={suppliers.length} />}
                    />
                </TabList>
            )}

            {tab === 'po' ? (
                pos.length > 0 ? (
                    <VStack gap={3} width="100%">
                        {pos.map((po) => (
                            <Card key={po.id} padding={3} elevation="none" style={{ width: '100%' }}>
                                <VStack gap={2}>
                                    <HStack justify="between" align="center" wrap="wrap" gap={2}>
                                        <HStack gap={2} align="center">
                                            <Text size="sm" weight="bold" className="pos-mono-code">{po.poNumber}</Text>
                                            <Badge
                                                variant={
                                                    po.status === 'RECEIVED'
                                                        ? 'success'
                                                        : po.status === 'CANCELLED'
                                                        ? 'error'
                                                        : 'warning'
                                                }
                                                label={
                                                    po.status === 'RECEIVED'
                                                        ? 'Diterima'
                                                        : po.status === 'CANCELLED'
                                                        ? 'Dibatalkan'
                                                        : 'Dipesan'
                                                }
                                            />
                                        </HStack>
                                        <Text size="sm" weight="bold" hasTabularNumbers>
                                            Rp {Number(po.totalAmount).toLocaleString('id-ID')}
                                        </Text>
                                    </HStack>

                                    <Text size="xsm" color="secondary">
                                        Supplier: <strong>{po.supplier?.name}</strong> ·{' '}
                                        {new Date(po.createdAt).toLocaleString('id-ID')}
                                    </Text>

                                    <div style={{ background: '#fafafa', borderRadius: 8, padding: '8px 10px', fontSize: 12.5 }}>
                                        {(po.items || []).map((it: any) => (
                                            <div key={it.id} style={{ display: 'flex', justifyContent: 'space-between', padding: '2px 0' }}>
                                                <span>
                                                    {it.productName} × <strong>{it.quantity}</strong>
                                                    {it.expiryDate ? ` · Exp ${it.expiryDate}` : ''}
                                                </span>
                                                <span style={{ fontWeight: 600 }}>
                                                    Rp {Number(it.subtotal).toLocaleString('id-ID')}
                                                </span>
                                            </div>
                                        ))}
                                    </div>

                                    <HStack gap={2} wrap="wrap" justify="end">
                                        <Button
                                            variant="ghost"
                                            size="sm"
                                            label="Kirim WA"
                                            icon={<MessageCircle size={14} />}
                                            onClick={() => openWhatsappPo(po)}
                                        />
                                        {po.status === 'ORDERED' && (
                                            <>
                                                <Button
                                                    variant="primary"
                                                    size="sm"
                                                    label="Terima Barang"
                                                    icon={<PackageCheck size={14} />}
                                                    onClick={() => handleReceivePo(po.id)}
                                                />
                                                <Button
                                                    variant="ghost"
                                                    size="sm"
                                                    label="Batalkan"
                                                    icon={<XCircle size={14} />}
                                                    onClick={() => handleCancelPo(po.id)}
                                                />
                                            </>
                                        )}
                                    </HStack>
                                </VStack>
                            </Card>
                        ))}
                    </VStack>
                ) : (
                    <Card padding={4} elevation="none">
                        <EmptyState
                            title={loading ? 'Memuat...' : 'Belum ada Purchase Order'}
                            description="Buat PO untuk mencatat kulakan dari supplier, menambah stok, memperbarui HPP rata-rata, dan melacak tanggal kedaluwarsa."
                        />
                    </Card>
                )
            ) : suppliers.length > 0 ? (
                <Grid columns={{ minWidth: 270, max: 3 }} gap={3}>
                    {suppliers.map((s) => (
                        <Card key={s.id} padding={3} elevation="none">
                            <VStack gap={2}>
                                <HStack justify="between" align="start">
                                    <VStack gap={0.5}>
                                        <Text size="sm" weight="bold">{s.name}</Text>
                                        <Text size="xsm" color="secondary">
                                            {s.poCount} PO · Total Rp {Number(s.totalPurchased || 0).toLocaleString('id-ID')}
                                        </Text>
                                    </VStack>
                                    <HStack gap={1}>
                                        <IconButton
                                            variant="ghost"
                                            size="sm"
                                            label="Edit supplier"
                                            icon={<Pencil size={14} />}
                                            onClick={() => {
                                                setEditingSupplier(s);
                                                setSupForm({
                                                    name: s.name || '',
                                                    phone: s.phone || '',
                                                    email: s.email || '',
                                                    address: s.address || '',
                                                    notes: s.notes || '',
                                                });
                                                setShowSupplierModal(true);
                                            }}
                                        />
                                        <IconButton
                                            variant="ghost"
                                            size="sm"
                                            label="Hapus supplier"
                                            icon={<Trash2 size={14} />}
                                            onClick={() => handleDeleteSupplier(s.id)}
                                        />
                                    </HStack>
                                </HStack>
                                {s.phone && (
                                    <HStack gap={1.5} align="center">
                                        <Phone size={13} color="#71717a" />
                                        <Text size="xsm" color="secondary">{s.phone}</Text>
                                    </HStack>
                                )}
                                {s.address && (
                                    <HStack gap={1.5} align="center">
                                        <MapPin size={13} color="#71717a" />
                                        <Text size="xsm" color="secondary">{s.address}</Text>
                                    </HStack>
                                )}
                            </VStack>
                        </Card>
                    ))}
                </Grid>
            ) : (
                <Card padding={4} elevation="none">
                    <EmptyState
                        title="Belum ada Supplier"
                        description="Tambahkan agen, distributor, atau grosir langganan toko Anda untuk mulai mencatat Purchase Order."
                    />
                </Card>
            )}

            {/* Supplier Modal */}
            <Modal
                isOpen={showSupplierModal}
                onClose={() => setShowSupplierModal(false)}
                title={editingSupplier ? 'Edit Supplier' : 'Tambah Supplier Baru'}
                width={480}
            >
                <form onSubmit={handleSaveSupplier}>
                    <VStack gap={3}>
                        <TextInput
                            label="Nama Supplier / Agen"
                            value={supForm.name}
                            onChange={(v) => setSupForm({ ...supForm, name: v })}
                            placeholder="Contoh: PT Sumber Makmur Grosir"
                            isRequired
                            width="100%"
                        />
                        <TextInput
                            label="Nomor Telepon / WhatsApp"
                            value={supForm.phone}
                            onChange={(v) => setSupForm({ ...supForm, phone: v })}
                            placeholder="0812xxxxxxxx"
                            width="100%"
                        />
                        <TextInput
                            label="Alamat"
                            value={supForm.address}
                            onChange={(v) => setSupForm({ ...supForm, address: v })}
                            placeholder="Alamat gudang / toko grosir"
                            width="100%"
                        />
                        <TextInput
                            label="Catatan"
                            value={supForm.notes}
                            onChange={(v) => setSupForm({ ...supForm, notes: v })}
                            placeholder="Jadwal kirim, tempo pembayaran, dll."
                            width="100%"
                        />
                        <HStack gap={2} justify="end" width="100%">
                            <Button type="button" variant="secondary" label="Batal" onClick={() => setShowSupplierModal(false)} width={isMobile ? '100%' : undefined} />
                            <Button type="submit" variant="primary" label="Simpan" width={isMobile ? '100%' : undefined} />
                        </HStack>
                    </VStack>
                </form>
            </Modal>

            {/* Purchase Order Modal */}
            <Modal
                isOpen={showPoModal}
                onClose={() => setShowPoModal(false)}
                title="Buat Purchase Order (Kulakan)"
                width={620}
            >
                <form onSubmit={handleCreatePo}>
                    <VStack gap={3}>
                        <Selector
                            label="Supplier"
                            value={poForm.supplierId}
                            onChange={(v) => setPoForm({ ...poForm, supplierId: String(v) })}
                            options={supplierOptions}
                            width="100%"
                        />

                        <VStack gap={2} width="100%">
                            <HStack justify="between" align="center" width="100%">
                                <Text size="sm" weight="semibold">Item Barang</Text>
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="sm"
                                    label="Tambah Baris"
                                    icon={<Plus size={14} />}
                                    onClick={() =>
                                        setPoForm((prev) => ({
                                            ...prev,
                                            items: [
                                                ...prev.items,
                                                { productId: '', quantity: 10, unitCost: 0, expiryDate: '', batchNumber: '' },
                                            ],
                                        }))
                                    }
                                />
                            </HStack>

                            {poForm.items.map((item, idx) => (
                                <Card key={idx} padding={2} elevation="none" style={{ background: '#fafafa', width: '100%' }}>
                                    <VStack gap={2}>
                                        <Selector
                                            label={`Produk #${idx + 1}`}
                                            value={item.productId}
                                            onChange={(v) => {
                                                const pid = String(v);
                                                const prod = products.find((p) => String(p.id) === pid);
                                                setPoForm((prev) => {
                                                    const next = [...prev.items];
                                                    next[idx] = {
                                                        ...next[idx],
                                                        productId: pid,
                                                        unitCost: prod ? Number(prod.costPrice || 0) : next[idx].unitCost,
                                                    };
                                                    return { ...prev, items: next };
                                                });
                                            }}
                                            options={productOptions}
                                            width="100%"
                                        />
                                        <Grid columns={2} gap={2}>
                                            <TextInput
                                                label="Qty (pcs)"
                                                value={String(item.quantity)}
                                                onChange={(v) =>
                                                    setPoForm((prev) => {
                                                        const next = [...prev.items];
                                                        next[idx] = { ...next[idx], quantity: Number(v.replace(/[^0-9]/g, '')) || 0 };
                                                        return { ...prev, items: next };
                                                    })
                                                }
                                                width="100%"
                                            />
                                            <TextInput
                                                label="Harga Beli / HPP (Rp)"
                                                value={String(item.unitCost)}
                                                onChange={(v) =>
                                                    setPoForm((prev) => {
                                                        const next = [...prev.items];
                                                        next[idx] = { ...next[idx], unitCost: Number(v.replace(/[^0-9]/g, '')) || 0 };
                                                        return { ...prev, items: next };
                                                    })
                                                }
                                                width="100%"
                                            />
                                        </Grid>
                                        <Grid columns={2} gap={2}>
                                            <div style={{ display: 'flex', flexDirection: 'column', gap: 4, width: '100%' }}>
                                                <label style={{ fontSize: 12.5, fontWeight: 500, color: '#18181b' }}>Tgl Kedaluwarsa (Opsional)</label>
                                                <input
                                                    type="date"
                                                    value={item.expiryDate}
                                                    onChange={(e) =>
                                                        setPoForm((prev) => {
                                                            const next = [...prev.items];
                                                            next[idx] = { ...next[idx], expiryDate: e.target.value };
                                                            return { ...prev, items: next };
                                                        })
                                                    }
                                                    style={{ height: 38, padding: '0 10px', borderRadius: 8, border: '1px solid #d4d4d8', fontSize: 13, width: '100%', boxSizing: 'border-box' }}
                                                />
                                            </div>
                                            <TextInput
                                                label="No. Batch (Opsional)"
                                                value={item.batchNumber}
                                                onChange={(v) =>
                                                    setPoForm((prev) => {
                                                        const next = [...prev.items];
                                                        next[idx] = { ...next[idx], batchNumber: v };
                                                        return { ...prev, items: next };
                                                    })
                                                }
                                                placeholder="LOT-01"
                                                width="100%"
                                            />
                                        </Grid>
                                    </VStack>
                                </Card>
                            ))}
                        </VStack>

                        <HStack justify="between" align="center" width="100%">
                            <Text size="sm" weight="semibold">Total PO:</Text>
                            <Text size="lg" weight="bold" hasTabularNumbers>
                                Rp {poTotal.toLocaleString('id-ID')}
                            </Text>
                        </HStack>

                        <Switch
                            label="Langsung Terima Barang (update stok & HPP rata-rata sekarang)"
                            value={poForm.receiveImmediately}
                            onChange={(checked) => setPoForm({ ...poForm, receiveImmediately: checked })}
                        />

                        <TextInput
                            label="Catatan PO"
                            value={poForm.notes}
                            onChange={(v) => setPoForm({ ...poForm, notes: v })}
                            placeholder="Catatan pengiriman atau nomor faktur agen"
                            width="100%"
                        />

                        <HStack gap={2} justify="end" width="100%">
                            <Button type="button" variant="secondary" label="Batal" onClick={() => setShowPoModal(false)} width={isMobile ? '100%' : undefined} />
                            <Button type="submit" variant="primary" label="Simpan PO" width={isMobile ? '100%' : undefined} />
                        </HStack>
                    </VStack>
                </form>
            </Modal>
        </VStack>
    );
};

export default Suppliers;
