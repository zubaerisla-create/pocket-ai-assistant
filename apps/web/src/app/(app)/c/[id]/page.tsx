import { notFound } from "next/navigation";
import { ChatView } from "@/features/chat/chat-view";
import { getMessages, getModels } from "@/lib/api";

export default async function ChatPage({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  const [messages, models] = await Promise.all([getMessages(id), getModels()]);
  if (!messages) notFound();
  return <ChatView key={id} conversationId={id} initial={messages} models={models} />;
}
