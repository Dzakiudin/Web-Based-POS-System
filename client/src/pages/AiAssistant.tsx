import { useEffect, useRef, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import {
    Sparkles,
    Send,
    TrendingUp,
    AlertTriangle,
    ShieldAlert,
    Package,
    Percent,
    RefreshCw,
    Bot,
    User,
    Settings as SettingsIcon,
    ArrowRight,
} from 'lucide-react';
import { Card } from '@astryxdesign/core/Card';
import { Button } from '@astryxdesign/core/Button';
import { Badge } from '@astryxdesign/core/Badge';
import { VStack } from '@astryxdesign/core/VStack';
import { HStack } from '@astryxdesign/core/HStack';
import { Grid } from '@astryxdesign/core/Grid';
import { Text } from '@astryxdesign/core/Text';
import { Heading } from '@astryxdesign/core/Heading';
import { TabList, Tab } from '@astryxdesign/core/TabList';
import { SegmentedControl, SegmentedControlItem } from '@astryxdesign/core/SegmentedControl';
import { IconButton } from '@astryxdesign/core/IconButton';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { useMediaQuery } from '@astryxdesign/core/hooks';
import PageHeader from '../components/PageHeader';
import { useToast } from '../components/Toast';
import api from '../lib/axios';

interface ChatItem {
    role: 'user' | 'assistant';
    content: string;
    provider?: string;
}

const QUICK_PROMPTS = [
    'Ringkasan performa toko hari ini',
    'Berapa laba rugi & net profit 30 hari terakhir?',
    'Produk apa saja yang paling laris?',
    'Stok apa yang menipis dan perlu restock?',
    'Produk apa yang slow-moving & butuh promo?',
    'Cek total piutang kasbon pelanggan',
    'Jam berapa toko paling ramai?',
    'Apakah ada anomali kasir mencurigakan?',
];

const renderFormattedLines = (text: string) => {
    return text.split('\n').map((line, idx) => {
        const parts = line.split(/(\*\*[^*]+\*\*|\*[^*]+\*)/g);
        return (
            <div key={idx} style={{ minHeight: line.trim() ? undefined : 8, lineHeight: 1.55 }}>
                {parts.map((part, pIdx) => {
                    if (part.startsWith('**') && part.endsWith('**')) {
                        return <strong key={pIdx}>{part.slice(2, -2)}</strong>;
                    }
                    if (part.startsWith('*') && part.endsWith('*') && part.length > 2) {
                        return <em key={pIdx}>{part.slice(1, -1)}</em>;
                    }
                    return <span key={pIdx}>{part}</span>;
                })}
            </div>
        );
    });
};

const AiAssistant = () => {
    const isMobile = useMediaQuery('(max-width: 768px)');
    const navigate = useNavigate();
    const toast = useToast();

    const [tab, setTab] = useState<'chat' | 'insights' | 'anomalies'>('chat');
    const [messages, setMessages] = useState<ChatItem[]>([
        {
            role: 'assistant',
            content:
                'Halo Owner! Saya **AI Asisten Bisnis** toko Anda. Saya terhubung langsung ke data real-time penjualan, stok, Laba Rugi (OpEx), kasbon, dan audit kasir.\n\nKetik pertanyaan atau pilih tombol cepat di bawah untuk mulai analisis.',
            provider: 'local',
        },
    ]);
    const [input, setInput] = useState('');
    const [sending, setSending] = useState(false);
    const [insights, setInsights] = useState<any>({ bundles: [], slowMoving: [], restockForecast: [] });
    const [anomaliesData, setAnomaliesData] = useState<any>({ summary: { total: 0, high: 0 }, anomalies: [] });
    const [loadingData, setLoadingData] = useState(true);
    const chatBottomRef = useRef<HTMLDivElement>(null);

    const fetchIntelligence = async () => {
        setLoadingData(true);
        try {
            const [insRes, anomRes] = await Promise.allSettled([
                api.get('/ai/insights'),
                api.get('/ai/anomalies'),
            ]);
            if (insRes.status === 'fulfilled') {
                setInsights(insRes.value.data || { bundles: [], slowMoving: [], restockForecast: [] });
            }
            if (anomRes.status === 'fulfilled') {
                setAnomaliesData(anomRes.value.data || { summary: { total: 0, high: 0 }, anomalies: [] });
            }
        } catch (err) {
            console.error(err);
        } finally {
            setLoadingData(false);
        }
    };

    useEffect(() => {
        fetchIntelligence();
    }, []);

    useEffect(() => {
        chatBottomRef.current?.scrollIntoView({ behavior: 'smooth' });
    }, [messages, sending]);

    const sendQuestion = async (questionText?: string) => {
        const q = (questionText ?? input).trim();
        if (!q || sending) return;

        const nextHistory = [...messages, { role: 'user' as const, content: q }];
        setMessages(nextHistory);
        setInput('');
        setSending(true);

        try {
            const res = await api.post('/ai/chat', {
                message: q,
                history: nextHistory.slice(-6).map((m) => ({ role: m.role, content: m.content })),
            });
            if (res.data?.warning) {
                toast.info(res.data.warning);
            }
            setMessages((prev) => [
                ...prev,
                {
                    role: 'assistant',
                    content: res.data?.reply || 'Tidak ada respons dari asisten.',
                    provider: res.data?.provider || 'local',
                },
            ]);
        } catch (e: any) {
            toast.error(e.response?.data?.message || 'Gagal menghubungi AI Asisten');
            setMessages((prev) => [
                ...prev,
                {
                    role: 'assistant',
                    content: 'Maaf, terjadi gangguan saat mengambil data analitik. Coba ulangi beberapa saat lagi.',
                },
            ]);
        } finally {
            setSending(false);
        }
    };

    const bundles = Array.isArray(insights?.bundles) ? insights.bundles : [];
    const slowMoving = Array.isArray(insights?.slowMoving) ? insights.slowMoving : [];
    const restock = Array.isArray(insights?.restockForecast) ? insights.restockForecast : [];
    const anomalies = Array.isArray(anomaliesData?.anomalies) ? anomaliesData.anomalies : [];

    return (
        <VStack gap={4} width="100%">
            <PageHeader
                title="AI Asisten & Analitik Cerdas"
                subtitle="Tanya data bisnis real-time, rekomendasi bundling Market Basket, prediksi stok, dan deteksi anomali kasir"
                badge={<Badge variant="neutral" label="AI Pro Max" />}
                actions={
                    <Button
                        variant="secondary"
                        label="Konfigurasi AI & Bot"
                        icon={<SettingsIcon size={15} />}
                        width={isMobile ? '100%' : undefined}
                        onClick={() => navigate('/settings')}
                    />
                }
            />

            {isMobile ? (
                <SegmentedControl
                    label="Tab AI asisten"
                    value={tab}
                    onChange={(v) => setTab(v as 'chat' | 'insights' | 'anomalies')}
                    size="sm"
                    layout="fill"
                    style={{ width: '100%' }}
                >
                    <SegmentedControlItem value="chat" label="Chat AI" />
                    <SegmentedControlItem value="insights" label={`Bundling (${bundles.length})`} />
                    <SegmentedControlItem value="anomalies" label={`Anomali (${anomalies.length})`} />
                </SegmentedControl>
            ) : (
                <div style={{ width: '100%', overflowX: 'auto' }}>
                    <TabList value={tab} onChange={(v) => setTab(v as any)} overflow="visible">
                        <Tab value="chat" label="Tanya AI Owner" icon={<Sparkles size={15} />} />
                        <Tab
                            value="insights"
                            label="Bundling & Restock"
                            icon={<TrendingUp size={15} />}
                            endContent={<Badge variant="neutral" label={bundles.length + slowMoving.length} />}
                        />
                        <Tab
                            value="anomalies"
                            label="Anomali Kasir"
                            icon={<ShieldAlert size={15} />}
                            endContent={
                                <Badge
                                    variant={anomalies.length > 0 ? 'error' : 'success'}
                                    label={anomalies.length}
                                />
                            }
                        />
                    </TabList>
                </div>
            )}

            {tab === 'chat' && (
                <Card padding={isMobile ? 3 : 4} elevation="none" style={{ width: '100%' }}>
                    <VStack gap={3} width="100%">
                        {/* Quick Prompt Chips */}
                        <div
                            className={isMobile ? 'pos-category-scroll' : undefined}
                            style={{
                                display: 'flex',
                                gap: 6,
                                flexWrap: isMobile ? 'nowrap' : 'wrap',
                                overflowX: isMobile ? 'auto' : 'visible',
                                width: '100%',
                            }}
                        >
                            {QUICK_PROMPTS.map((qp) => (
                                <button
                                    key={qp}
                                    type="button"
                                    disabled={sending}
                                    onClick={() => sendQuestion(qp)}
                                    style={{
                                        padding: '6px 11px',
                                        borderRadius: 999,
                                        border: '1px solid #e4e4e7',
                                        background: '#fafafa',
                                        color: '#27272a',
                                        fontSize: 12,
                                        fontWeight: 600,
                                        cursor: 'pointer',
                                        textAlign: 'left',
                                        flexShrink: 0,
                                        whiteSpace: 'nowrap',
                                    }}
                                >
                                    {qp}
                                </button>
                            ))}
                        </div>

                        {/* Chat History */}
                        <div
                            style={{
                                display: 'flex',
                                flexDirection: 'column',
                                gap: 12,
                                minHeight: isMobile ? 340 : 380,
                                maxHeight: isMobile ? 460 : 520,
                                overflowY: 'auto',
                                padding: 12,
                                borderRadius: 12,
                                background: '#fafafa',
                                border: '1px solid #e4e4e7',
                                width: '100%',
                                boxSizing: 'border-box',
                            }}
                        >
                            {messages.map((m, i) => {
                                const isUser = m.role === 'user';
                                return (
                                    <div
                                        key={i}
                                        style={{
                                            display: 'flex',
                                            justifyContent: isUser ? 'flex-end' : 'flex-start',
                                            width: '100%',
                                        }}
                                    >
                                        <div
                                            style={{
                                                maxWidth: isMobile ? '92%' : '78%',
                                                padding: '10px 14px',
                                                borderRadius: 14,
                                                background: isUser ? '#18181b' : '#ffffff',
                                                color: isUser ? '#ffffff' : '#18181b',
                                                border: isUser ? 'none' : '1px solid #e4e4e7',
                                                fontSize: 13.5,
                                                boxShadow: '0 1px 2px rgba(0,0,0,0.03)',
                                            }}
                                        >
                                            <HStack gap={1.5} align="center" style={{ marginBottom: 4 }}>
                                                {isUser ? <User size={13} /> : <Bot size={14} color="#059669" />}
                                                <span style={{ fontSize: 11, fontWeight: 700, opacity: 0.75 }}>
                                                    {isUser ? 'Owner / Admin' : `AI Asisten · ${m.provider || 'local'}`}
                                                </span>
                                            </HStack>
                                            <div>{renderFormattedLines(m.content)}</div>
                                        </div>
                                    </div>
                                );
                            })}
                            {sending && (
                                <div style={{ fontSize: 12.5, color: '#71717a', padding: '4px 8px' }}>
                                    Menganalisis data toko secara real-time...
                                </div>
                            )}
                            <div ref={chatBottomRef} />
                        </div>

                        {/* Chat Input Bar */}
                        <form
                            onSubmit={(e) => {
                                e.preventDefault();
                                sendQuestion();
                            }}
                            style={{ display: 'flex', gap: 8, width: '100%' }}
                        >
                            <input
                                type="text"
                                value={input}
                                onChange={(e) => setInput(e.target.value)}
                                placeholder="Tanya apa saja soal omzet, profit, stok, kasbon..."
                                disabled={sending}
                                style={{
                                    flex: 1,
                                    minWidth: 0,
                                    height: 40,
                                    padding: '0 14px',
                                    borderRadius: 10,
                                    border: '1px solid #d4d4d8',
                                    fontSize: 13.5,
                                    outline: 'none',
                                    background: '#ffffff',
                                }}
                            />
                            <Button
                                type="submit"
                                variant="primary"
                                label={isMobile ? '' : 'Kirim'}
                                icon={<Send size={15} />}
                                isLoading={sending}
                            />
                        </form>
                    </VStack>
                </Card>
            )}

            {tab === 'insights' && (
                <VStack gap={4} width="100%">
                    <HStack justify="between" align="center" width="100%" gap={2}>
                        <Heading level={5} weight="bold">
                            {isMobile ? 'Bundling (Market Basket)' : 'Rekomendasi Bundling (Market Basket Analysis)'}
                        </Heading>
                        <div style={{ flexShrink: 0 }}>
                            {isMobile ? (
                                <IconButton
                                    variant="ghost"
                                    size="sm"
                                    label="Segarkan data"
                                    icon={<RefreshCw size={15} />}
                                    onClick={fetchIntelligence}
                                />
                            ) : (
                                <Button
                                    variant="ghost"
                                    size="sm"
                                    label="Segarkan"
                                    icon={<RefreshCw size={14} />}
                                    onClick={fetchIntelligence}
                                    isLoading={loadingData}
                                />
                            )}
                        </div>
                    </HStack>

                    {bundles.length > 0 ? (
                        <Grid columns={{ minWidth: 280, max: 3 }} gap={3}>
                            {bundles.map((b: any, idx: number) => (
                                <Card key={idx} padding={3} elevation="none">
                                    <VStack gap={2}>
                                        <HStack justify="between" align="center">
                                            <Badge variant="success" label={`Cocok ${b.confidencePercent}%`} />
                                            <Text size="xsm" color="secondary">{b.coPurchaseCount}x dibeli bareng</Text>
                                        </HStack>
                                        <Text size="sm" weight="bold">
                                            {b.productAName} + {b.productBName}
                                        </Text>
                                        <div style={{ fontSize: 12.5, color: '#52525b' }}>
                                            Harga normal: <span style={{ textDecoration: 'line-through' }}>Rp {Number(b.normalCombinedPrice).toLocaleString('id-ID')}</span>
                                            <br />
                                            Saran paket: <strong style={{ color: '#047857' }}>Rp {Number(b.suggestedBundlePrice).toLocaleString('id-ID')}</strong>
                                        </div>
                                        <Button
                                            variant="secondary"
                                            size="sm"
                                            width="100%"
                                            label="Buat Aturan Promo"
                                            icon={<Percent size={14} />}
                                            onClick={() => navigate('/discounts')}
                                        />
                                    </VStack>
                                </Card>
                            ))}
                        </Grid>
                    ) : (
                        <Card padding={4} elevation="none">
                            <EmptyState
                                title="Belum cukup data transaksi kombinasi"
                                description="Semakin banyak transaksi dengan 2+ item, mesin Market Basket akan otomatis menemukan pasangan bundling terbaik."
                            />
                        </Card>
                    )}

                    <Heading level={5} weight="bold">Prediksi Stok Habis (Smart Restock)</Heading>
                    {restock.length > 0 ? (
                        <Grid columns={{ minWidth: 260, max: 3 }} gap={3}>
                            {restock.map((r: any) => (
                                <Card key={r.productId} padding={3} elevation="none">
                                    <VStack gap={2}>
                                        <HStack justify="between" align="center">
                                            <Text size="sm" weight="bold">{r.name}</Text>
                                            <Badge
                                                variant={r.estimatedDaysLeft <= 3 ? 'error' : r.estimatedDaysLeft <= 7 ? 'warning' : 'neutral'}
                                                label={r.estimatedDaysLeft <= 0 ? 'Habis' : `~${r.estimatedDaysLeft} hari lagi`}
                                            />
                                        </HStack>
                                        <Text size="xsm" color="secondary">
                                            Stok: <strong>{r.stock}</strong> · Laju jual: <strong>{r.dailyVelocity}/hari</strong> ({r.sold30d} pcs/30h)
                                        </Text>
                                        <div style={{ padding: '6px 10px', borderRadius: 8, background: '#f4f4f5', fontSize: 12 }}>
                                            Saran kulakan 14 hari: <strong>+{r.suggestedOrderQty} pcs</strong>
                                            {r.estimatedCost > 0 && ` (± Rp ${Number(r.estimatedCost).toLocaleString('id-ID')})`}
                                        </div>
                                        <Button
                                            variant="ghost"
                                            size="sm"
                                            width="100%"
                                            label="Buat PO ke Supplier"
                                            icon={<ArrowRight size={14} />}
                                            onClick={() => navigate('/suppliers')}
                                        />
                                    </VStack>
                                </Card>
                            ))}
                        </Grid>
                    ) : (
                        <Card padding={3} elevation="none">
                            <Text size="sm" color="secondary">Belum ada produk dengan velocity tinggi yang mendekati habis.</Text>
                        </Card>
                    )}

                    <Heading level={5} weight="bold">Produk Slow-Moving (Modal Mengendap)</Heading>
                    {slowMoving.length > 0 ? (
                        <Grid columns={{ minWidth: 260, max: 3 }} gap={3}>
                            {slowMoving.map((s: any) => (
                                <Card key={s.productId} padding={3} elevation="none">
                                    <VStack gap={2}>
                                        <HStack justify="between" align="center">
                                            <HStack gap={1.5} align="center">
                                                <Package size={14} color="#71717a" />
                                                <Text size="sm" weight="bold">{s.name}</Text>
                                            </HStack>
                                            <Badge variant="warning" label={`Terjual ${s.sold30d}/30h`} />
                                        </HStack>
                                        <Text size="xsm" color="secondary">
                                            Stok mengendap: <strong>{s.stock} pcs</strong> (± Rp {Number(s.tiedCapital).toLocaleString('id-ID')})
                                        </Text>
                                        <Button
                                            variant="secondary"
                                            size="sm"
                                            width="100%"
                                            label={`Saran Diskon ${s.suggestedDiscountPercent}%`}
                                            icon={<Percent size={14} />}
                                            onClick={() => navigate('/discounts')}
                                        />
                                    </VStack>
                                </Card>
                            ))}
                        </Grid>
                    ) : (
                        <Card padding={3} elevation="none">
                            <Text size="sm" color="secondary">Perputaran stok sehat — tidak ada produk slow-moving menonjol.</Text>
                        </Card>
                    )}
                </VStack>
            )}

            {tab === 'anomalies' && (
                <VStack gap={3} width="100%">
                    {anomalies.length > 0 ? (
                        anomalies.map((a: any) => (
                            <Card key={a.id} padding={3} elevation="none" style={{ width: '100%' }}>
                                <HStack justify="between" align="start" gap={3}>
                                    <VStack gap={1}>
                                        <HStack gap={2} align="center">
                                            <AlertTriangle
                                                size={16}
                                                color={a.severity === 'HIGH' ? '#dc2626' : '#d97706'}
                                            />
                                            <Text size="sm" weight="bold">{a.title}</Text>
                                            <Badge
                                                variant={a.severity === 'HIGH' ? 'error' : a.severity === 'MEDIUM' ? 'warning' : 'neutral'}
                                                label={a.severity}
                                            />
                                        </HStack>
                                        <Text size="sm" color="secondary">{a.description}</Text>
                                        {a.detectedAt && (
                                            <Text size="xsm" color="secondary">
                                                Terdeteksi: {new Date(a.detectedAt).toLocaleString('id-ID')}
                                            </Text>
                                        )}
                                    </VStack>
                                </HStack>
                            </Card>
                        ))
                    ) : (
                        <Card padding={4} elevation="none" style={{ width: '100%' }}>
                            <EmptyState
                                title="Operasional Kasir Aman"
                                description="Tidak terdeteksi selisih kas minus besar, void/refund berulang, maupun diskon ekstrem dalam 14–30 hari terakhir."
                            />
                        </Card>
                    )}
                </VStack>
            )}
        </VStack>
    );
};

export default AiAssistant;
